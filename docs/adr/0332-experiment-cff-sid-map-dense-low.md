# ADR 0332: CFF の小さい SID を直接索引で引く試行

Status: proposed

## 文脈

[root ADR 0329](0329-experiment-small-prepared-subset-profile.md) の SourceSansPro-Regular.otf、prepared Unicode 10 retain-gids は、長さモードの試行版でも Rust/HarfBuzz cycles 比1.821646だった。5秒/1ms の試行版 sample は、top-of-stack で `SidMap::add` に817標本、`cff::create` に170標本を記録した。現行 `SidMap::add` は非標準 SID のたびに `BTreeMap::entry` を使い、対応する `Vec` に追加する。CFF のこの部分が小さい subset の実際の計時経路である。

## 調査した事項

先行 `d8ed17aa` は `SidMap` を非標準 SID から391を引いた値が16 bit以下の直接索引 `Vec<u32>` と、それを超える値の `BTreeMap` に分けた。この変更は `crates/sofel-subset/src/tables/cff/mod.rs` の `SidMap` 型と `add`/`get` の内部だけで切り出せる。通常の CFF SID は16 bitだが DICT operand はより大きい値を取れるため、大きい値の fallback は残す。低位配列の論理的な最大は65536要素×4 byte=262144 byteであり、Vec の実容量は別に記録する。

同じ先行コミットの `Remap` は、subroutine の低密度 closure を `back.binary_search` で引く変更でもある。現行 `SubrClosure::iter` は `BitSet` と `BTreeSet` を連結して昇順を保つが、SourceSans の top-of-stack では `Remap::biased` は上位に出なかった。`Remap` の変更まで同時に含めると `SidMap` の効果を分けられないため、今回の trial には含めない。

## 実装すること

[root ADR 0322](0322-experiment-subset-output-hash-outside-timing.md) の固定試行版を基準とする隔離コピーで、`SidMap` の内部だけに先行の低位直接索引と高位 `BTreeMap` fallback を移植する。標準 SID、`UNDEF_SID`、大きい値、重複値に対して、戻り値、挿入順、元の SID への参照を保つ。既存の `sidmap.vector.len()>0x8000` の失敗条件と CFF 出力は変えない。

固定 corpus の SourceSans 10 retain を、基準と trial の同一 `SOFEL_0322_NO_HASH=1`、同一 C 参照と filter/shard で先に比べる。計時外の Rust/HarfBuzz 全バイト照合と短い CFF 境界テストを通した後に、3組の elapsed/cycles/instructions と CPU sample を採り、`SidMap::add` の標本が減ったか確かめる。

## 実装しないこと

`Remap` の疎な subroutine 検索、CFF accelerator cache、連続コピー、cmap、serializer と公開 API は変更しない。これらは先行コミットで別の差分だが、SourceSans の `SidMap` に対する単独効果の判断には含めない。

## 不変条件

`SidMap` の `vector` は最初に見た非標準 SID の順を保ち、同じ SID は同じ索引を返す。標準 SID と `UNDEF_SID` はそのまま返し、大きい DICT 値も高位 map で従来どおり扱う。CFF 不正入力の失敗、CFF 出力全バイト、subset API と確保上限を保つ。

## 受けいれ条件

- A1: 小さい、重複、16 bit境界、高位、未登録 SID の `add`/`get` と既存 CFF テストが通る。低位配列の長さは65536要素を超えず、固定 corpus の実容量を記録する。
- A2: 固定72項目の Rust 出力を基準と全バイト照合し、同じ72項目で HarfBuzz の出力とも全バイト一致する。異なる項目を隠さず記録する。
- A3: SourceSans 10 retain の同一範囲を基準と trial で3組計測し、elapsed/cycles/instructions と HB 比、CPU sample、並行条件を保存する。正しさを満たさない値は性能達成に使わない。

## テスト設計

既存 `sofel-subset` の CFF テストと、`SidMap` の列 `UNDEF_SID`、標準末尾、391、65926、65927、`u32::MAX-1` の重複・挿入順を確かめるテストを `-j2` で実行する。固定72項目の出力比較には[root ADR 0322](0322-experiment-subset-output-hash-outside-timing.md) の `--once` と計時外 dump を再利用する。SourceSans は[root ADR 0329](0329-experiment-small-prepared-subset-profile.md) で1行を確認済みの filter と `SOFEL_SHARD=2/8` を使う。3組の順を反転し、CPU sample は `SOFEL_ONLY=1` の同一対象に5秒/1msで接続する。

## トレードオフ

直接索引は `BTreeMap` の探索を減らす一方、SID の最大値に比例して Vec を広げる。16 bitの上限を固定しているが、小さい subset でも論理長262144 byteまで広がり得る。実容量は Vec の成長率によってこれを超え得るため、計時外の診断で測る。SID が低位に偏らない font では改善しない可能性がある。その場合も実測を research に残し、この案を reject できる。

## 参考文献

- sofel `675e3109` と[root ADR 0322](0322-experiment-subset-output-hash-outside-timing.md) 固定試行版、`crates/sofel-subset/src/tables/cff/mod.rs:340-372, 1469-1485, 2177-2190`。
- sofel `d8ed17aa`、`crates/sofel-subset/src/tables/cff/mod.rs:417-464, 508-550`。
- sofel、`docs/research/2026-12-30-hb-ft-2x/raw/subset-small-0329-trial-sans10-profile-1.txt:966-975` と [root ADR 0329](0329-experiment-small-prepared-subset-profile.md)。
