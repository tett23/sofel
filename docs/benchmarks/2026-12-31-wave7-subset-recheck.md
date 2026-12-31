# HB/FT 2x 追試記録: Wave 7（`07bd0f2d`）`subset` 系 4 件の再計測

この記録は、[2026-12-31-hb-ft-2x-wave5-to-wave7.md](2026-12-31-hb-ft-2x-wave5-to-wave7.md)（変更不可）で検出した `subset` 系 4 件の IPC 急落について、同一の `07bd0f2d` バイナリを用いて再現確認した結果である。

## 結論

6 条件の再計測すべてで IPC 低下は再現せず、`07bd0f2d` 自体はコード退行を含んでいなかった。
`subset` および `subset range` は全 `72/72` 項目が対 HarfBuzz サイクル比 `<= 0.495` を満たしている。
この結果、Wave 7（`07bd0f2d`）の実効達成件数は契約差 43 件を除く `422/452`（`93.4%`）、残る `> 0.50` 項目は 30 件（`shaping` / `first shaping` 計 29 件と `cid` 1 件）である。

## 計測条件

- 対象バイナリ: `wave7-1.tsv` / `wave7-2.tsv` と同一の `.worktrees/bench-wave7/bench/target/release/sofel-bench`（`07bd0f2d`、`fat` LTO、`codegen-units=1`、`panic=abort`）。
- 追試 1（`adr0451-subset-ipc.tsv`）: `--filter "subset"`、`SOFEL_PAIRED_MS=250`、負荷平均 `7.24 -> 5.38`。
- 追試 2（3-shard 再実行）: `SOFEL_SHARD=0..2/3`、`--filter "subset"`。
- 同値性: `sofel-bench --once --filter "subset" --testdata target/testdata` が終了コード 0 で一致。

## 再計測結果（対 HarfBuzz）

| フォント | 項目 | Wave 7 記録 (`cyc` / `IPC` / 比) | 追試 1 (`cyc` / `IPC` / 比) | 3-shard (`cyc` / `IPC` / 比) |
| --- | --- | --- | --- | --- |
| `NotoNastaliqUrdu-Bold` | `subset prepared (2322 characters)` | `126,550` / `2.79` / `0.689` | `73,266` / `4.96` / `0.394` | `68,266` / `5.17` / `0.379` |
| `Roboto-Regular` | `subset prepared (2322 characters)` | `157,096` / `3.39` / `0.604` | `100,539` / `5.28` / `0.386` | `100,680` / `5.30` / `0.387` |
| `Mplus1p-Regular.ttf` | `subset unicode range 10000` | `2,739,428` / `3.65` / `0.503` | `2,319,883` / `4.32` / `0.426` | `2,350,302` / `4.26` / `0.430` |
| `Mplus1p-Regular.ttf` | `subset unicode range 10000, retain-gids` | `2,733,092` / `3.61` / `0.503` | `2,326,499` / `4.24` / `0.434` | `2,310,918` / `4.27` / `0.425` |

`wave7-1.tsv` / `wave7-2.tsv` の一時的なサイクル増（`hb_cyc` 不変）はバイナリのコード退行ではなく、計測時のマシン状態または実行環境要因と推測される。
