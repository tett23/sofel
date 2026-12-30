# ADR 0295: 一回の admission 内で重複 subtable 検証を再利用する試行

Status: proposed

## 文脈

faceを使い回せない初回でも、同じadmission内の重複参照の検証を省けるか評価する。
[root ADR 0292](0292-experiment-cold-plan-profile-entry.md) のGulzarプロファイルでは `subtable_body` が437標本、`children::chain` が306標本だった。
現在のlookup走査はoffsetごとにsubtableを検証し、同じ子へ戻ったときの結果を保持しない。
実フォント内の同一subtable再訪率は未計測なので、診断で重複量を確かめてから最適化を評価する。

## 調査した事項

`sanitize/lookups.rs` の98行以降は通常とextensionの各参照から `subtable_body` を呼ぶ。
`sanitize/children.rs` のsets走査は各ruleを取得して検査する。
contextの `parse_for_sanitize` は既に子の読み取りを抑制する方式であり、通常parseとの単純な二重検証とは断定できない。

検証には共有の操作budgetがある。
`Budget::take` は飽和減算後に残量が正か判定し、`fits` は厳密な小なりを使う。
したがって検証結果だけをmemoしてbudget消費を省くと、従来拒否していた入力を受理し得る。
lookupのvisited数とextension型の整合性検査も外側にある。

## 実装すること

第一段階は一回のassess内でsubtable再訪を数える診断とする。
基底テーブル内のoffset、スライス長、GSUB/GPOS、実効lookup typeをキーとし、呼出数、一意数、反復数、成功時budget消費を記録する。
対象は0292の固定4フォントで、同じ先頭行と新規plan反復を使う。
同じsubtableの再訪が少ない場合は、その負例を記録して本案を打ち切れる。

最適化は `subtable_body` の成功だけを一回のassessに閉じた小さいmemoへ保存する。
キー一致時も、外側のoffset検査、lookup visited数、extension型検査は従来どおり実行する。
保存する値は成功、総budget消費、成功に必要な最小残量とする。
残量が保存した必要量未満なら元の検証を実行し、失敗時の短絡順序と残量を維持する。
十分なら同じ総消費量を課金して成功を返す。

必要残量は各takeとfitsの直前までの累積消費を含めて求める。
単純な総消費だけで十分と仮定せず、ゼロ消費、厳密境界、飽和を含めて元の操作列と照合する。
失敗結果、未完了結果、memoに収まらないキーは保持せず、既存経路へ戻す。
子rule個別のmemoや外部face cacheは本試行へ追加しない。

## 型と容量

memoは最大256entryの固定長領域とし、空slotまたはキーと成功費用を持つ。
初回試行は直接対応方式とし、衝突時には元の検証を実行してentryを置き換える。
全キーを比較してからhitと判定し、hashだけで同一性を決めない。
assess開始時に初期化し、終了時に破棄する。
追加ヒープ確保を行わず、実際のスタック量と初期化費を報告する。

## 実装しないこと

admission条件、予算上限、visited上限、検証順序、既存lazy構築を変更しない。
未知formatを新たに拒否したり、不正子を無視したりしない。
別assessや別faceへ結果を持ち越さない。

## 不変条件

- I1: 全入力のAdmissionと終了時budget残量は対照と一致する。
- I2: 必要残量不足、memo衝突、失敗入力は従来の検証順序と結果を維持する。
- I3: lookup visited数、extension型検査、全shape出力とflagsを維持する。
- I4: memoは一回のassess内に限り、固定容量と追加ヒープ確保0を満たす。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 同一offsetの反復、異なる実効type | 正しいキーだけを共有する | I1, I3 |
| 必要残量の直前、同値、直後 | 元と同じ受理と残量になる | I1, I2 |
| null、切れたsubtable、未知format | 元と同じ結果になる | I1, I2 |
| narrow/wide list、extension型不一致 | 外側の検査を省かない | I3 |
| 256件超とhash衝突 | 元経路へ戻って同じ結果を返す | I2, I4 |

## 受けいれ条件

- A1: 既存sanitize適合テストと不正入力、固定乱数のバイト変異でAdmissionとbudgetを対照照合する。
- A2: 重複量とhit率を非計時で記録し、通常ビルドでは診断カウンターを除く。
- A3: 0292のpreflightを通し、新規plan単独と既存first全体を同じ準備条件で3回以上測る。
- A4: サイクル数、命令数、プロファイル、スタック量、初期化費、4フォントの退行を記録する。
- A5: 重複不足や速度退行もresearchに追記し、結果をbenchmarksへ保存する。

## テスト設計

`root_adr0295_i1_i2_budget_replay` でtake/fits列とmemoの必要残量計算を境界照合する。
`root_adr0295_i1_i3_admission_equivalence` で正常、不正、重複参照を元の検証へ突き合わせる。
`root_adr0295_i4_bounded_memo` で衝突と容量超過を検査する。
正常shapeだけの一致では受けいれず、不正入力のAdmission一致を必須にする。

## トレードオフ

重複が少ない場合は固定領域の初期化とキー照合が純増になる。
共有子がrule単位だけに現れる場合、本試行のsubtable粒度では改善しない。
プロファイルの標本数からhit率や削減率を推定せず、単独試行の計測で判断する。

## 参考文献

- [root ADR 0292](0292-experiment-cold-plan-profile-entry.md)
- `docs/research/2026-12-30-hb-ft-2x/raw/fresh-plan-gulzar-profile.txt` 278行と279行。
- `crates/sofel-read/src/layout/sanitize/lookups.rs` 29行、98行以降。
- `crates/sofel-read/src/layout/sanitize/children.rs` 9行から21行、setsとchain。
- `crates/sofel-read/src/layout/context.rs` 505行と616行のparse_for_sanitize。
