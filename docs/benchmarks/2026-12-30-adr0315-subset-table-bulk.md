# root [ADR 0315](../adr/0315-experiment-subset-table-bulk-copy.md): サブセットのテーブル一括処理（未コミットの記録）

## 対象

固定 `675e3109` に、対照と試行の両方へ `Serializer::u16s`、`alloc`、`note_held` を追加した。試行だけに `c8bb480b..6b73da8f` の `crates/sofel-subset` 16ファイルの差分を加え、各ファイルを `6b73da8f` の blob と照合した。serializer の object 表現と公開 `object` シグネチャ、repacker は変えていない。未コミットの決定は `docs/adr/0315-experiment-subset-table-bulk-copy.md` にある。最初の trial ビルドは二つの helper が足りず失敗したため、失敗ログと修復は[調査記録](../research/2026-12-30-hb-ft-2x/subset-table-bulk-0315.md)に残した。

## 条件と照合

両経路は同じ隔離 `target/paired` と pinned C 参照を使い、`CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_DEBUG=1 cargo build --offline --release --manifest-path bench/Cargo.toml --target-dir target/paired -j2` で順番にビルドした。対照は24分13秒、試行は9分51秒で成功した。固定実行体 SHA-256 は対照 `070d57e2cf699f0da5f21ca1cdd50d74ae882d8ea5f0d39cd42adbd7d8804336`、試行 `68937e5e59b32e19978358cf05d69796fef2a3fe308891b2521f05f17ee0c884`。`libharfbuzz.a` は `9dbd48d76d6e8a83ccfdccf2b26ff0369b4fe2e36320169d6aa09eff384800c3`、`libfreetype.a` は `da91384ae5bbcbeaf29d7549189bc747df9e84739a2b0f4c0d2c8e0fb328e6b8`。採取環境は profile が示す macOS 27.0、ARM64。[対照ビルド](../research/2026-12-30-hb-ft-2x/raw/subset-table-bulk-control-helper-build.log)と[試行ビルド](../research/2026-12-30-hb-ft-2x/raw/subset-table-bulk-trial-helper-build.log)を保存した。

`--once --filter 'subset (|subset prepared |subset unicode range |preprocess' --testdata target/testdata` は両経路で exit 0。サブセット出力の75件は[バイト照合表](../research/2026-12-30-hb-ft-2x/raw/subset-table-bulk-helper-byte-comparison.tsv)で75/75一致し、非空の実出力72件、空の失敗 marker 3件だった。`--once` の stderr 84行も両経路で完全一致した。`sofel-write --test serialize -j2` は14件、`sofel-subset -j2` は402件成功した。

## 性能

`zsh /private/tmp/sofel-0315-paired-helper.zsh` は `SOFEL_PAIRED_MS=150` と上記の明示フィルタで各経路75項目を3プロセス測り、順序は対照→試行、試行→対照、対照→試行とした。全6 TSV は75行で、全行の item prefix を検査した。[計測スクリプトの写し](../research/2026-12-30-hb-ft-2x/raw/subset-table-bulk-paired-helper.zsh)、[項目別 cycles/instructions/HB 比](../research/2026-12-30-hb-ft-2x/raw/subset-table-bulk-helper-summary.tsv)、[項目別経過時間](../research/2026-12-30-hb-ft-2x/raw/subset-table-bulk-helper-elapsed-summary.tsv)を保存した。各比は同じ番号のプロセスの試行/対照を求め、その3値の中央値とした。下表の幾何平均は項目別中央値から計算した。

生ログは[対照1](../research/2026-12-30-hb-ft-2x/raw/subset-table-bulk-control-helper-1.tsv)・[試行1](../research/2026-12-30-hb-ft-2x/raw/subset-table-bulk-trial-helper-1.tsv)、[試行2](../research/2026-12-30-hb-ft-2x/raw/subset-table-bulk-trial-helper-2.tsv)・[対照2](../research/2026-12-30-hb-ft-2x/raw/subset-table-bulk-control-helper-2.tsv)、[対照3](../research/2026-12-30-hb-ft-2x/raw/subset-table-bulk-control-helper-3.tsv)・[試行3](../research/2026-12-30-hb-ft-2x/raw/subset-table-bulk-trial-helper-3.tsv)に保存した。

| 項目群 | 件数 | cycles 試行/対照 | instructions 試行/対照 | 経過時間 試行/対照 | HB 比 対照→試行 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 実サブセット | 72 | 0.687221 | 0.604088 | 0.769747 | 0.957853→0.664926 |
| preprocess | 3 | 1.087886 | 1.067073 | 1.339102 | 0.202377→0.228399 |

実サブセットで HB 比0.50以下は0件から12件になった。preprocess は退行し、Roboto-Regular の preprocess は cycles 1.319059倍、instructions 1.274928倍、経過時間 1.600546倍だった。`.worktrees/hb-ft-2x-subset-table-bulk/crates/sofel-subset/src/prepared.rs:314-329` の `Prepared::glyf_trimmed` は全 glyph を走査しており、退行要因の候補である。この複合差分から単独の寄与は断定できない。実サブセット群の HB 比の幾何平均は0.50を超えている。

## CPU profile と限界

Mplus1p と Source Han Sans の `subset unicode range 10000` と retain-gids の有無を含む4項目で、対照と試行の `/usr/bin/sample` 8秒を採取した。[対照 profile](../research/2026-12-30-hb-ft-2x/raw/subset-table-bulk-control-profile.txt)と[試行 profile](../research/2026-12-30-hb-ft-2x/raw/subset-table-bulk-trial-profile.txt)を保存した。この profile は HB と sofel を順番に実行する混合範囲のため、両者の全標本数から最適化箇所の寄与を直接読まない。続けて `SOFEL_ONLY=1 SOFEL_SHARD=3/4 SOFEL_PAIRED_MS=15000` を指定し、SourceHanSans-Regular_subset.otf の `subset unicode range 10000` だけを各1行実行して両経路の `/usr/bin/sample` 5秒を採取した。[対照単独 profile](../research/2026-12-30-hb-ft-2x/raw/subset-table-bulk-han-control-profile.txt)と[試行単独 profile](../research/2026-12-30-hb-ft-2x/raw/subset-table-bulk-han-trial-profile.txt)を保存した。最初の広いフィルタ `subset|preprocess` は対象外 item を29件拾ったので、本計時には使っていない。
