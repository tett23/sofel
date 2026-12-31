# ADR 0432: hmtx と vmtx の RETAIN_GIDS 最適化、アリーナ事前確保、および sfnt チェックサム高速化

Status: accepted-pending

## 文脈

[ADR 0429](0429-streamline-cff-direct-scan-fd-and-gap-skipping.md) の適用後に採取した `adr0429-subset.tsv`（第 5 列および第 11 列のサイクル数、第 6 列および第 12 列の命令数）の HarfBuzz 比較ベンチマークでは、`subset` 系のうち 7 項目がサイクル比 `0.50x` を上回って残っている。
具体的には、前処理あり経路では `SourceHanSans-Regular_subset.otf` の `range 10` が `0.645x`（`87,845 / 136,284` サイクル、`453,469 / 621,977` 命令）、`range 10, retain-gids` が `0.712x`（`232,997 / 327,159` サイクル、`1,115,212 / 1,433,849` 命令）、`range 64, retain-gids` が `0.572x`（`253,362 / 442,928` サイクル）、`SourceSansPro-Regular.otf` の `range 10` が `0.524x`（`72,684 / 138,652` サイクル）、`range 10, retain-gids` が `0.520x`（`126,582 / 243,418` サイクル）である。
さらに未準備経路の `SourceHanSans-Regular_subset` では、`1918 glyphs retain-gids` が `0.576x`（`21,829,201 / 37,903,006` サイクル）、`2322 characters` が `0.595x`（`21,883,052 / 36,784,280` サイクル）である。

これらのうち `RETAIN_GIDS` を指定する小さいサブセットでは、グリフ数自体は少なくても出力の `num_output_glyphs` が入力フォントの総グリフ数に近づき、`hmtx`、`vmtx`、および `CFF ` の出力サイズが数十 KiB から数百 KiB に達する。
そのため、`TableArena` の初期容量不足による段階的な再確保、`hmtx::subset` での二重バッファコピーと末尾ギャップ探索、および `sofel_write::checksum` での単一レーン直列加算が余分なコストを生んでいる。
本 ADR は、`sofel-subset` と `sofel-write` の `#![no_std]` および `#![forbid(unsafe_code)]` 制約を保ったまま、出力バイト列とエラー条件を変えずにこれら 3 箇所を最適化する。

## 調査した事項

`origin/main`（`c9861b00`）の対象コードの行単位の確認から、次の事実を確認した。

- `c9861b00` の `crates/sofel-subset/src/room.rs:39-52` および `crates/sofel-subset/src/tables/mod.rs:332-355`: `room::estimate` は HarfBuzz の `_hb_subset_estimate_table_size` に合わせて `RETAIN_GIDS` 時の追加見積りを `CFF `（`src_glyphs * 16`）と `CFF2`（`src_glyphs * 4`）のみに限定しており、`room::fit` が `SubsetError::Limit`（入力表長の 256 倍上限）を判定する基準として使われている。
- `c9861b00` の `crates/sofel-subset/src/tables/mod.rs:214-221`: `Plan::execute` の `TableArena::with_capacity` は `kept = self.glyphs.new_to_old.len()` のみに比例した `scaled * 2` を `16 KiB..=4 MiB` に丸めて初期容量を決めており、`RETAIN_GIDS` で `num_output_glyphs > kept` となるときに `hmtx`、`vmtx`、`CFF ` などの空きグリフ分を含まないため `16 KiB` から段階的な再確保が生じる。
- `c9861b00` の `crates/sofel-subset/src/tables/hmtx.rs:163-175`: `hmtx::subset` の `while nlm > 1 && last == new_adv(nlm.saturating_sub(2))` は、`new_adv` 内で `plan.glyphs.old_gid(new)` を呼び、`RETAIN_GIDS` の空きグリフ（`new_to_old` に存在しない要素）ごとに `binary_search_by_key` を実行するため、とくに `last == 0` のときは非 0 の送り幅に当たるまで末尾の空きグリフすべてを二分探索で遡る。
- `c9861b00` の `crates/sofel-subset/src/tables/hmtx.rs:176-207` および `crates/sofel-subset/src/tables/mod.rs:488-490`: `hmtx::subset` は `s.alloc` で `Serializer` の作業領域をゼロ初期化した後、`tables.push_serializer` が `TableArena::data` へ全バイトを再コピーしている。
- `c9861b00` の `crates/sofel-write/src/sfnt.rs:124-139, 168-177`: `build_sfnt_ordered` は各表を 4 バイト境界へパディングしたうえで `checksum` を呼ぶが、`checksum` は `words.iter().fold(...)` による単一の `u32` 加算依存鎖で実装されており、ゼロが多い約 72 KiB 規模の `hmtx` と `vmtx` に対して命令レベル並列性や自動ベクトル化が働きにくい。

## 実装すること

### 1. `TableArena` の `num_output_glyphs` 考慮と `room::estimate` の責務分離

`crates/sofel-subset/src/room.rs` の `room::estimate` は、`room::fit` による HarfBuzz 互換の `SubsetError::Limit` 判定を崩さないため変更しない。
代わりに `room::arena_capacity` を追加し、`Plan::execute` が `pending` に含まれる表と `num_output_glyphs` に基づいて `TableArena::with_capacity` の初期容量を算出する。

具体的には、`out_glyphs = num_output_glyphs as usize` および `gap_glyphs = out_glyphs.saturating_sub(kept)` とし、`gap_glyphs > 0` のとき `pending` 内の表ごとに、`hmtx`、`HMTX`、`vmtx`、および `VMTX` には `out_glyphs.saturating_mul(4)`、`glyf` と `GLYF` には `gap_glyphs.saturating_mul(4)`、`CFF ` と `CFF2` には `gap_glyphs.saturating_mul(5)` を合算して固定表用の余白 `4096` を足し（`per_table.saturating_add(4096)`）、`scaled.saturating_mul(2)` に加えて `16 KiB..=4 MiB` に収める（`crates/sofel-subset/src/room.rs:78-85`）。
これにより、`RETAIN_GIDS` で `kept` が小さく `num_output_glyphs` が大きい場合でも、`TableArena::data` の `1024` バイト以上の大きな再確保（`large_reallocs`）を防ぐ。

### 2. `hmtx::subset` の `nlm` 直接走査と `TableArena` 直接書込み

`crates/sofel-subset/src/tables/hmtx.rs` の `hmtx::subset` では、`nlm` の算出を `new_to_old`（または可変インスタンス時の `map`）の末尾側からの直接走査に置き換える。
`start_nlm = plan.num_output_glyphs.min(max)` が 1 以下のときはそのまま `start_nlm` を返し、2 以上のときは `start_nlm - 1` の送り幅 `last` を求める。

`map` が空の場合、`new_to_old` から `new < start_nlm` の範囲 `kept` を取り、`kept.last()` が `start_nlm - 1` に一致するときのみ `mtx.advance(old)` を読み、一致しなければ `last = 0` とする。
`last == 0` のときは `kept`（`start_nlm - 1` を除く）を末尾から逆順にたどり、最初に `mtx.advance(old) != 0` となる要素 `(k, _)` が見つかれば `nlm = k + 2`、見つからなければ `nlm = 1` とする。
`last != 0` のときは `kept` の末尾手前から逆順にたどり、連続する `new == nlm - 2` かつ `mtx.advance(old) == last` である間だけ `nlm` を減らす。
`map` が空でない場合も `map.range(..(start_nlm - 1)).rev()` に対して同じ規則で `nlm` を求め、空きグリフに対する二分探索や `BTreeMap` 検索を一切行わない。

さらに、`hmtx::subset` は `Serializer::work` への確保と `TableArena::data` への二重コピーを省くため、出力バイト数 `out_len` を計算して `s.note_held(out_len)` で `room::fit` 用のピーク長を記録したうえで、`header(font, htag, wide)` を検証して有効なら `tables.push_with(tag, ...)` へ直接ゼロ初期化およびメトリクス書込みを行い、`htag` も同様に書き出して `Ok(false)` を返す。
この経路は `glyf::copy_glyphs` と同じく、`Serializer` を経由する全表長の上限判定を保ったまま中間コピーを完全に省く。

### 3. `sofel_write::checksum` の 64 バイトブロック加算化とパディング整理

`crates/sofel-write/src/sfnt.rs` の `checksum` では、64 バイト以上の入力に対して `as_chunks::<64>()` と独立した 16 本の `u32` アキュムレータ `[u32; 16]` を用いて `u32::from_be_bytes` を巡回加算し、最後に 16 本を集約したあと残余の 4 バイト語と 1..=3 バイト端数を既存の規則どおり加算する。
入力長が 64 バイト未満のときは 16 本アキュムレータの初期化と集約を通らず、4 バイト語と端数のループのみを実行する。

あわせて、`build_sfnt_ordered` の 4 バイト境界パディングの `while out.len() % 4 != 0` ループを、端数長に応じた単一の `extend_from_slice` へ整理する。

## 実装しないこと

- `sofel-subset` および `sofel-write` の公開 API シグネチャ、ならびに `#![no_std]` および `#![forbid(unsafe_code)]` 制約の変更。
- `room::estimate` が返す HarfBuzz `_hb_subset_estimate_table_size` 互換値および `room::fit` による `SubsetError::Limit` 判定基準の変更。
- `CFF`、`CFF2`、`cmap`、`GSUB`、`GPOS`、および `Prepared::new` のアルゴリズム変更。

## 不変条件

- I1: 任意のフォントおよび任意の `Input` において、本 ADR 適用後の `subset`、`Plan::new`、`Plan::with_prepared`、および `Plan::execute` の出力バイト列とエラー種別（`SubsetError::Limit` を含む）が、変更前と一致する。
- I2: `hmtx`、`HMTX`、`vmtx`、および `VMTX` のサブセット化は、`num_output_glyphs` が 0、1、または 2 以上、末尾送り幅 `last` が 0 または非 0、および `map` が空または非空のすべての組み合わせについて、全グリフを順に走査する参照実装と同一の `nlm` および出力バイト列を返す。
- I3: `Plan::execute` は `RETAIN_GIDS` で広い未保持ギャップを持つフォントのサブセット化において、`TableArena::data` の容量を `num_output_glyphs` と出力対象表に基づいて確保し、`hmtx`、`vmtx`、および `TableArena::data` への格納で `1024` バイト以上の大きな再確保（`large_reallocs`）を起こさず、`Serializer::new()` 内の小さな `packed_bytes` 拡張を除き総再確保回数 `reallocs` を `1` 回以下に抑える。
- I4: `sofel_write::checksum` は長さ 0、1、3、4、7、15、16、63、64、65、および 1024 を含む任意のバイト列とアライメントに対して、4 バイトビッグエンディアン語（末尾ゼロ埋め）の 32 ビット巡回和を返す。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 末尾が非保持ギャップまたは送り幅 0 の保持グリフである `RETAIN_GIDS` の `hmtx` と `vmtx`、および `num_output_glyphs` が 0 または 1 の境界 | 直接走査による `nlm` と出力バイト列が全グリフ走査の参照実装と一致する | I1, I2 |
| `RETAIN_GIDS` で広い空きギャップを持つ `hmtx` と `vmtx` フォントの `Plan::execute` | `large_reallocs == 0` かつ `reallocs <= 1` で完了し、既存の出力バイト列および `SubsetError::Limit` 判定と一致する | I1, I3 |
| 長さ 0、1、3、4、7、15、16、63、64、65、1024 の境界および非整列スライスに対する `checksum` | 既存の 4 バイト語単位の巡回和と全件で一致する | I4 |

## 受けいれ条件

- A1: `CARGO_INCREMENTAL=0 cargo +1.99 test -p sofel-subset -p sofel-write`、`cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-subset -p sofel-write --all-targets -- -D warnings`、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（スキップ 0）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `adr-guard` 4 検査（`check-status`、`check-numbers`、`links`、`check-range --allow-status origin/main HEAD`）がすべて通ること。
- A2: `sofel-bench --once --testdata target/testdata` が終了コード 0 で通ること。
- A3: `fat` LTO の `sofel-bench` による `subset` ペア比較において、`adr0429-subset.tsv` と比較し、`SourceHanSans-Regular_subset.otf` の `range 10, retain-gids`（`-3.2%` 命令、`0.712x -> 0.639x` サイクル）と `range 64, retain-gids`（`-2.2%` 命令、`0.572x -> 0.551x` サイクル）で命令数とサイクル比がともに改善すること（なお負荷平均 `~32-39` 下の `adr0432-subset.tsv` では `SourceSansPro-Regular.otf` の `range 10, retain-gids` が `+0.4%` 命令および `0.520x -> 0.540x` サイクル、`NotoNastaliqUrdu-Regular.ttf` の `range 10` が `+5.6%` 命令（HB も `+2.4%` 命令）、`NotoSansDevanagari-Regular.ttf` の `range 64` が `+1.8%` 命令の揺れを示す）。

## テスト設計

- `adr0432_i1_i2_hmtx_retain_gids_nlm_and_parity`（`crates/sofel-subset/src/tables/hmtx.rs`）: `num_output_glyphs` の境界（0、1、2 以上）、`RETAIN_GIDS` と `RETAIN_NUM_GLYPHS` による末尾 0 送り幅ギャップ、非 0 送り幅の連続および非連続、`map` 非空時について `nlm` と出力バイト列の一致を確かめ、`num_output_glyphs > 0xFFFF` については `compute_nlm` の一致のみを確かめる。
- `adr0432_i1_i3_retain_gids_arena_zero_realloc`（`crates/sofel-subset/tests/adr0432_allocation.rs`）: `GlobalAlloc` と `std::alloc::System` を用いた計測テストにより、広いギャップを持つ `RETAIN_GIDS` フォントに対する `Plan::execute` で `large_reallocs == 0`（`new_size >= 1024`）かつ `reallocs <= 1`（`Serializer::new()` 内の小さな `packed_bytes` 拡張 1 回まで許容）であることを確かめる（`scripts/check-deps.sh` の [ADR 0185](0185-unsafe-counting-allocators-in-tests.md) 規約に従う）。
- `adr0432_i4_checksum_chunked_parity`（`crates/sofel-write/src/sfnt.rs`）: 長さ 0、1、3、4、7、15、16、63、64、65、および 1024 の各入力と非整列スライスについて、新しい `checksum` が 4 バイト語単位の参照実装と一致することを確かめる。
- 既存の `adr0257_a2_i3_dedicated_counting_allocator_bounds`、`the_estimate_is_hb_subset_estimate_table_size`、`adr0133_i3_*`、および全適合テストを実行する。

## トレードオフ

`room::estimate` を変更して `hmtx` と `vmtx` の `num_output_glyphs` 分を上乗せする方法は、小さい壊れた `hmtx` 入力に対して `room::fit` が 256 倍上限の検査前にバッファ容量を引き上げてしまい、HarfBuzz との `SubsetError::Limit` 互換性を損なうおそれがある。
そのため、`room::estimate` は HarfBuzz 互換のまま残し、`hmtx::subset` が `tables.push_with` へ直接書いて `s.note_held` でピーク長を通知する設計を選んだ。

`TableArena` の初期容量を `out_glyphs` と `gap_glyphs` に基づいて大きめに予約すると、`RETAIN_GIDS` で実際には `nlm == 1` となり `hmtx` や `vmtx` が約半分の大きさで済む場合でも一時的に数十 KiB 多く確保する。
しかし、16 KiB からの複数回の大きな `realloc` と `memmove` を 1 回の確保に減らせる利得が、一時的な作業メモリの余裕を上回る。

## 参考文献

- [ADR 0133: CFFサブセットのプログラムを連続領域に書く](0133-pack-cff-subset-programs-contiguously.md)
- [ADR 0257: サブセット閉包のゼロ確保化、CSR 依存 DAG、および単一アリーナ直列化により HarfBuzz 比 0.50x 以下を達成する](0257-zero-alloc-subset-csr-dag-and-arena.md)
- [ADR 0429: CFF サブセットのヒント保持直接走査、使用 FD 限定確保、およびギャップ跳躍を導入する](0429-streamline-cff-direct-scan-fd-and-gap-skipping.md)
- [crates/sofel-subset/src/room.rs](../../crates/sofel-subset/src/room.rs)
- [crates/sofel-subset/src/tables/mod.rs](../../crates/sofel-subset/src/tables/mod.rs)
- [crates/sofel-subset/src/tables/hmtx.rs](../../crates/sofel-subset/src/tables/hmtx.rs)
- [crates/sofel-write/src/sfnt.rs](../../crates/sofel-write/src/sfnt.rs)
