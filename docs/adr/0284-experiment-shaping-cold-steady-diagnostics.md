# ADR 0284: shaping の初回構築と定常照合の費用を分離して診断する試行

Status: proposed

## 文脈

次のshaping最適化を選ぶため、既存入力で初回の計画構築費と定常時の照合回数を分離して記録する。
`2026-12-30-hb-ft-2x/raw/baseline.tsv` では、HB比0.50以下はfirst shapingが6/21件、steady shapingが0/22件だった。
サイクル比の幾何平均はそれぞれ0.656と1.438である。
初回だけの改善で定常時の達成数が増えるとは判断できない。

## 調査した事項

既存のfirst shapingは計画構築だけを測る項目ではない。
`bench/src/shape.rs` の369行以降ではFont生成、UnicodeBuffer作成、ShapePlan構築、shapeを含む。
定常経路は計画を再利用する。
したがって、firstとsteadyの値を単純に引いて計画構築費とすることはできない。

先行の索引試行には退行がある。
[root ADR 0269](0269-experiment-forward-gsub-backward-skip-links.md) の試行は22項目のサイクル前後比が幾何平均1.182だった。
[root ADR 0275](0275-experiment-gsub-context-subtable-candidates.md) と [root ADR 0277](0277-experiment-lazy-gsub-context-candidates.md) もGulzarの対象入力を改善しなかった。
この診断では索引やキャッシュの実装を前提にしない。

## 実装すること

基準のフォントとテキストを固定し、次の4組を診断する。
数値はbaselineのsofelサイクル数をHBサイクル数で割った値である。

| フォントと入力 | steady | first | 選ぶ理由 |
| --- | ---: | ---: | --- |
| Roboto-Regular / en-thelittleprince.txt | 1.469 | 1.795 | 通常のLatin入力と初回費用を調べる |
| NotoSansDevanagari-Regular / hi-words.txt | 1.381 | 0.585 | Indicの段階処理と定常時の差を調べる |
| Gulzar-Regular / fa-thelittleprince.txt | 1.134 | 1.460 | 候補索引の退行を照合回数から調べる |
| NotoSansDuployan-Regular / duployan.txt | 1.579 | 1.712 | 文脈照合と隣接走査の大きい入力を調べる |

Fontのblob、face index、テキストのハッシュ、行分割、方向、script、language、features、variation、scaleを保存する。
firstは既存と同じ先頭行、steadyは既存と同じ行集合と順序を使う。
同じプロセス内でHBとsofelを交互に実行し、両側の成功または失敗と出力を確認する。
既存のOpenTypeメトリクスとshape経路を維持する。

初回診断は既存first全体とShapePlan単独の二系列を設ける。
ShapePlan単独ではFont、入力buffer、解決済みpropertiesを計時前に用意し、毎回新しいplanを構築する。
HB側も同じface、properties、features、variationに対する新しいplanを作り、plan再利用APIのキャッシュhitを構築費として測らない。
planの破棄は両側とも構築計時の外とし、保持容量と破棄費を別に記録する。
この単独系列は新しいfaceを作る既存firstと別名で報告する。

CPUプロファイルは初回全体とplan単独を別々に採取する。
sofelではsanitize、layoutの準備、feature map、shaper固有データ、AAT検証、確保に分け、inclusiveとexclusive標本を区別する。
HBでもplan構築の対応する範囲を記録する。
関数名から分類できない標本は未分類として残す。

定常診断は準備済みのplanと同じ入力で、lookup呼出、subtable候補、候補の棄却、rule試行、文脈比較、隣接走査を数える。
文脈比較はinput、backtrack、lookaheadに分け、最初に失敗した位置を記録する。
位置は各rule内の論理比較番号とし、bufferの絶対位置と混同しない。
失敗理由はglyphまたはclass不一致、coverage不一致、buffer端、glyph propertyによるskip、操作上限に分ける。
成功、nested lookup、`max_ops` の消費も別に数え、同じ処理を重複集計した値を合算しない。

カウンターを有効にした診断と時間計測は別ビルドにする。
通常の性能測定では診断コードと保持領域をコンパイル時に除去する。
HB側にも同じ意味で対応する診断点を置ける項目だけを比較し、対応しないカウンターを同名で扱わない。
参照側の診断用差分と固定コミットを保存する。

## 実装しないこと

索引、キャッシュ、lookup順序、rule順序、計画の遅延構築、および公開APIを変更しない。
不正入力の検証や `max_ops` を省かない。
診断カウンターを含む実行時間を性能改善の判定に使わない。

## 型とデータ構造

診断キーは入力ID、エンジン、GSUBまたはGPOS、lookup番号、subtable番号、rule番号、文脈方向、失敗位置、失敗理由とする。
未取得の番号は `Option` で表し、番号0を欠測に使わない。
集計値は飽和するu64とし、飽和の有無を別に記録する。
全キーを保持する場合は使用容量を報告し、上限で打ち切った記録は完全な分布として扱わない。

## 不変条件

- I1: 診断の有無で全glyph ID、cluster、advance、offset、glyph flags、成功または失敗が一致する。
- I2: 診断の有無でlookupとruleの訪問順、`max_ops` の消費と終了条件が一致する。
- I3: 時間計測用ビルドは診断カウンターの更新と追加保持領域を含まない。
- I4: coldとsteadyで対象入力、準備範囲、planの再利用条件を識別して記録する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 代表4入力の全行 | 診断の有無で全出力が一致する | I1, I2 |
| 空入力、候補なし、最初の比較で失敗 | 試行と棄却が定義どおりに数えられる | I1, I2 |
| input、backtrack、lookaheadの末尾で失敗 | 論理位置と理由が区別される | I1, I2 |
| nested lookup、操作上限到達 | 同じ順序と同じ上限で終了する | I2 |
| 新規planと再利用plan | 初期化範囲の違いが記録に残る | I3, I4 |

## 受けいれ条件

- A1: 代表4入力で診断前後の全出力と制御上の消費量が一致する。
- A2: 同一プロセス内で順序を交替した3回以上のCPUサイクル数、命令数、経過時間を記録する。
- A3: cold構築のプロファイルとsteadyの比較数、失敗位置分布を入力別に保存する。
- A4: 各候補領域を全除去した場合と半減した場合の上限を、同じ入力の時間割合から算出する。
- A5: 根拠が不足した領域、退行した既存案との対応、次の最適化を選べなかった結果も `docs/research/` に残す。

## テスト設計

`root_adr0284_i1_i2_diagnostic_equivalence` で診断ありとなしの全出力、操作数、訪問順を比較する。
`root_adr0284_i2_failure_positions` で短い固定入力の試行数と失敗理由を手計算と照合する。
`root_adr0284_i3_counter_free_build` で通常ビルドに診断更新が含まれないことを生成コードとビルド設定で確認する。
I4は記録した準備範囲とハーネスの計時区間を読解して確認する。

効果上限はカウンターの件数だけから算出しない。
カウンターを除いた同じ入力のプロファイルと区間計時で割合pを求め、全除去ならp、半減ならp/2を短縮の上限として示す。
重なるinclusive標本を足し合わせず、標本不足や分類不能の場合は上限を未確認とする。
結果は測定スナップショットを `docs/benchmarks/`、解釈と次の候補を `docs/research/` に保存する。

## トレードオフ

診断ビルドは時間とメモリを余分に使うため、カウンター値と性能値を別の実行から得る。
4入力で特定できた負荷を全22steady入力へ外挿せず、次の最適化試行では全体への退行を改めて検証する。
この試行は恒久的な性能予算を設定しない。

## 参考文献

- `docs/research/2026-12-30-hb-ft-2x/raw/baseline.tsv` 270行から289行。Pythonのcsvで第5列を第11列で除して集計した。
- `bench/src/shape.rs` 229行以降と369行以降。
- `crates/sofel-shape/src/layout/apply.rs` の `apply_lazy_lookup_at`、`match_input`、`match_backtrack`、`match_lookahead`。
- `docs/research/2026-12-30-hb-ft-2x/raw/string-plans-baseline-profile.txt` 194行以降と `shape-subtables-generic-profile.txt` 926行以降。
- `docs/benchmarks/2026-12-30-hb-ft-2x-forward-gsub-backward-skip.md`、`2026-12-30-hb-ft-2x-gsub-context-subtable-candidates.md`、`2026-12-30-hb-ft-2x-lazy-gsub-candidates.md`。
