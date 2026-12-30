# ADR 0292: 新規 ShapePlan の反復構築を専用入口でプロファイルする試行

Status: proposed

## 文脈

新規計画の構築費を部分処理へ分解し、次の最適化の根拠を得る。
[root ADR 0284](0284-experiment-shaping-cold-steady-diagnostics.md) のplan単独サイクル比はRoboto6.12、Devanagari4.80、Gulzar122.91、Duployan62.34だった。
初回全体の比は1.49、0.56、1.46、1.59であり、plan単独の倍率だけから全体の削減量を決められない。
一回の構築は短く、既存入口では事前の全行 `first_difference` がプロファイルを占めるため、反復専用入口を設ける。

## 調査した事項

現在の `ShapePlan::new` は `Font::shaping_tables` を経てselectiveな構築へ進む。
`Font::shaping_tables` は埋め込み済みのhandleがあれば再利用し、なければGDEF、GSUB、GPOSのadmissionを評価する。
`Layout::for_planning_with_tables` はヘッダを読み、LookupAccelをまだ構築しない。
構築中にはfeature map、variation選択、shaper固有データ、AATの分岐もある。
どれが対象4入力の時間差を支配するかは未確認である。

既存のplan診断は通常の `first_difference` の後に入る。
HB bufferをshapeしてから新規planを取得する前準備もある。
これらの順序とcache状態を記録し、単に別入口へ移しただけでcoldの契約が同じとみなさない。

## 実装すること

対象は0284と同じRoboto、Devanagari、Gulzar、Duployanの4入力とし、各テキストの固定先頭行を使う。
フォントblob、face index、先頭行の開始位置と長さ、ハッシュ、方向、properties、features、variation、scaleをmanifestへ保存する。
ファイル読み込みとproperties解決を構築ループの外で行う。
各反復で新しいplanを作り、plan cacheや前反復のplanを返さない。

preflightとプロファイルを別入口にする。
preflightは全行のHB比較と既存テストを実行し、ソースと入力manifestに結びつけた結果を保存する。
profile入口はmanifest一致を確認して専用ループへ直接入り、全行shapeや `first_difference` を実行しない。
正確性検査を省略した計測を適合確認済みと報告せず、対応するpreflight結果を併記する。

## CLI の契約

```text
sofel-bench --plan-preflight --case <roboto|devanagari|gulzar|duployan> --manifest <path>
sofel-bench --profile-fresh-plan --case <case> --manifest <path> --engine <sofel|hb|paired> --seconds 10
```

`--help` はprofile入口が計画構築だけを反復し、preflightを実行しないことを表示する。
準備完了後に `PROFILE_READY engine=<engine> case=<case> scope=fresh-plan` を出し、この通知後にプロファイラを接続する。
終了時に構築回数、成功数、構築と破棄の区間合計、設定を保存する。
sampleはsofelとHBを別実行で採取し、pairedは同一プロセス内の交互比較に使う。

## 計測範囲

基準系列は0284と同じ準備済みface状態を再現し、その状態をmanifestへ記録する。
HBは非cachedの新規plan APIを使い、双方の初回だけの値と反復後の値を分ける。
新規plan反復は新規face全体のcold計測とは異なるため、既存first系列を残す。
Fontまたはfaceの作成、plan作成、plan破棄を混ぜた一つの値で報告しない。

通常版のCPUプロファイルは構築と破棄を含むループを観測する。
構築と破棄の計時区間は分け、破棄の標本を構築費へ含めない。
planを大量に保持して破棄を後回しにせず、常に一つずつ作成して破棄する。
`black_box` 等で構築を消去させず、成功と必要最小限のplan観測を記録する。

部分構築の診断版には非重複の区間を設ける。
admission、layoutヘッダ、feature map、variation選択、AAT、shaper固有データ、残りの構築に分け、区間外時間も残す。
入れ子のinclusive時間を足し合わせず、関数呼出回数と確保回数も記録する。
区間計時の費用は通常版の外側計時と比較し、短い区間の値が計測費に埋もれる場合は未確定とする。

事前評価済みShapingTablesを使う既存APIの比較は、追加の分解系列として別名で測る。
その準備費も保存し、準備を計時外へ移した値を元のcold構築の改善として扱わない。

## 実装しないこと

sanitize、GDEF検証、未訪問lookupの扱い、lazy構築条件、公開APIの意味論を変更しない。
`with_prepared_chain_rules` やeager layoutを基準経路へ追加しない。
この診断で最適化方式を選択したことにはしない。

## 不変条件

- I1: 専用入口と既存入口で同条件のplanを使った全glyph情報、位置、flags、終了状態が一致する。
- I2: 全反復で新規planを構築し、両エンジンの準備と破棄範囲を識別する。
- I3: preflightとprofileのソース、入力manifest、参照ライブラリが一致する。
- I4: 部分計時診断を通常の性能値へ混入させず、保持plan数を一定にする。

| 条件 | 期待 | 不変条件 |
| --- | --- | --- |
| 代表4入力の固定先頭行 | propertiesとplan出力が既存と一致する | I1 |
| 初回と反復後、sofelとHB | 毎回新規構築で準備状態を区別する | I2 |
| manifestまたはソース変更 | 対応するpreflightなしに測定を確定しない | I3 |
| 通常版と部分計時版 | 診断費と標本範囲を分離する | I4 |

## 受けいれ条件

- A1: preflightで既存の全行照合と専用planの出力照合を通す。
- A2: PROFILE_READY後のスタックが新規plan構築ループに入り、first_differenceを含まないことを確認する。
- A3: 各入力で3回以上の交互計測とsofel/HB別のプロファイルを採取する。
- A4: 部分処理の割合と全除去または半減時の上限を、同じ入力と計測範囲から報告する。
- A5: 不十分な標本や診断費による未確定値もresearchへ記録し、性能スナップショットをbenchmarksへ保存する。

## テスト設計

`root_adr0292_i1_plan_entry_equivalence` で既存入口と専用入口のplanによる全出力を比較する。
`root_adr0292_i2_fresh_plan_lifecycle` で反復ごとの新規構築と破棄を診断する。
`root_adr0292_i3_manifest_gate` で入力変更とpreflight結果の不一致を検出する。
I4は通常ビルドの生成コード、区間の包含関係、保持数を検査する。

## トレードオフ

新規planの反復はCPU cacheとallocatorが温まるため、初回全体を代表しない。
部分構築の切り分けは最適化を選ぶ証拠に使い、HBとの倍率だけで処理の削除を判断しない。
既存のlazy方式と検証を維持したまま省ける処理が特定できた場合だけ、次の実装ADRを起案する。

## 参考文献

- [root ADR 0284](0284-experiment-shaping-cold-steady-diagnostics.md)
- [root ADR 0244](0244-zero-copy-container-shaping-table-and-text-work-reuse.md)
- [root ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- `docs/research/2026-12-30-hb-ft-2x/raw/shape-diagnostics-plan-summary.tsv`。
- `crates/sofel-font/src/lib.rs` 931行、`crates/sofel-shape/src/plan.rs` 492行から594行、`layout/mod.rs` 1308行。
- `.worktrees/hb-ft-2x-shape-diagnostics/bench/src/shape.rs` 358行以降のfirst_differenceとplan診断。
