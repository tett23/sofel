# ADR 0311: 既存の準備済み Font と Builder で新規 plan 構築を比較する

Status: proposed

## 文脈

[root ADR 0292](0292-experiment-cold-plan-profile-entry.md) の新規 plan 診断を、同じ face を使い別の properties と features でも新規 plan を作る利用へ広げる。
既存 API の admission 再利用と layout header 再利用の効果を分離し、ライブラリの最適化を追加する前に利用条件ごとの費用を確定する。

## 調査した事項

`crates/sofel-font/src/lib.rs:931` の `Font::shaping_tables` は、保持済みの結果がなければ三つの layout table に既存の admission 検証を行う。
同ファイルの `with_shaping_tables` は結果をコピーした Font 内へ保持し、その後の呼出は検証済み slice を再利用する。
`ShapingTables` の private な slice は元データの寿命に束縛され、拒否された table は None として保持される。

`crates/sofel-shape/src/plan.rs:319` の `ShapePlanBuilder` は Font と ShapingTables と Layout を保持する。
`build` は同じ Font から location に対応する instance を作り、layout を clone して properties と features に応じた新規 plan を作る。
既存テストには Duployan と Latin の異なる properties に対する builder 利用があるが、本試行の性能と全出力は未確認である。
確認コマンドは `sed -n '319,375p;488,545p;1234,1268p' crates/sofel-shape/src/plan.rs` と `sed -n '350,410p;918,960p' crates/sofel-font/src/lib.rs` である。

## 実装すること

診断用 shape harness にだけ三つの経路を設ける。
U は未準備の Font を保持して毎回 `ShapePlan::new`、T は `Font::with_shaping_tables` の結果を保持して毎回 `ShapePlan::new`、B は同じ Font から作った `ShapePlanBuilder` を保持して毎回 `build` を呼ぶ。
どの経路も新規 plan を作り、前回の plan や shape 出力を返さない。
独立した ShapingTables を別の Font に組み合わせない。

対象は 0292 と同じ Roboto、Devanagari、Gulzar、Duployan の四ケースである。
既存の固定先頭行と元の properties/features を基準系列として保持する。
追加系列は同じテキストに対し、script を Latn と Dupl のうち元と異なる方へ変更した properties、および元 features の末尾へ全範囲 `kern=0` を一つ追加した features の組を交互に使う。
追加系列は構築条件を変える検証用で、通常言語入力の結果と混ぜない。
解決済み properties、feature の順序と範囲、location、scale、フォントとテキストのハッシュ、先頭行位置を manifest に固定する。
U/T/B/HB は各系列で同じ manifest を使う。

HB は同じ immutable face を保持し、cached plan 取得 API を使わず毎回新規 plan を構築する。
同じプロセスで U/T/B と HB を交互に測り、順序を反転した反復も保存する。
新規 plan の破棄費は構築費と別に報告し、profile のループには両方が含まれることを明記する。

## 計測範囲

cold は入力 bytes をメモリに読み込んだ状態から、各回新しい Font または HB face を作り、各経路の準備と最初の plan 構築までを含める。
準備単独、plan 構築、合計を別々に記録し、T/B の前払いを合計から隠さない。
HB の遅延準備が初回 plan 内で起きる場合も、cold 合計には含める。

warm は同じ face と各経路の準備状態を保持し、同じ manifest の一巡を非計時で両側に実行した後、毎回新規 plan を作る。
U は Font を保持しても admission を保持しない経路のままとする。
保持容量と初回準備時間を併記し、利用回数による償却を計算する。
ファイル I/O、properties 解決、全出力照合、診断カウンターは通常の plan 計時から外し、両側で同じ範囲にする。

## 実装しないこと

ライブラリの新 API、admission の検証省略、plan cache、出力 cache、既存判定の緩和は行わない。
同じ face の保持ができない利用まで warm の結果を一般化しない。

## 不変条件

- I1: U/T/B の同じ入力の glyph ID、cluster、全位置、flags、エラーは完全一致する。
- I2: HB との全出力比較結果は U/T/B で変化せず、不一致の系列は同等性能達成に数えない。
- I3: warm でも全呼出が新規 plan を構築し、両エンジンが同じ face と入力条件を保持する。
- I4: 準備費と保持容量を経路別に報告し、cold 合計に必要な準備を含める。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 四ケースの全行と固定先頭行 | 全出力と HB 差分の一致 | I1, I2 |
| 別 properties/features の交互利用と元設定への復帰 | 状態が混じらない | I1, I3 |
| 最初の face と反復後の face | 新規 plan と準備範囲を確認 | I3, I4 |

## 受けいれ条件とテスト設計

A1 は `root_adr0311_i1_i2_*` で四ケースの全行を preflight し、上記の全出力を比較する。
A2 は `root_adr0311_i3_*` で診断専用版の構築回数と呼出 API を確認する。
plan のアドレスは allocator が再利用し得るため、新規構築の判定には使わない。
A3 は `root_adr0311_i4_*` の集計検査と、四ケースの cold/warm 各系列を同条件で三回以上測る手順で確認する。

profile は preflight と別入口とし、準備完了通知の後に新規 plan 反復を採取する。
CPU プロファイルはエンジンと U/T/B とケースを明示して保存し、cold は新規 face と準備を含む別反復入口を使う。
時間、cycles、instructions、構築数、保持容量、命令と profiler の入口、実際のコマンドを記録する。
診断カウンターを無効にした計時版を用い、対応する preflight の入力とビルド識別子を付ける。

## トレードオフ

T/B は最初の準備費と保持容量を増やし、繰り返す新規構築の費用を減らす可能性がある。
B の layout clone と plan 固有の処理は残るため、admission の割合だけから利得を断定しない。
改善、退行、効果なし、比較不一致を `docs/research/2026-12-30-hb-ft-2x/` に追記し、計測記録は `docs/benchmarks/` に新規保存する。

## 参考文献

- [Font と ShapingTables](../../crates/sofel-font/src/lib.rs)
- [ShapePlan と Builder](../../crates/sofel-shape/src/plan.rs)
- [元の四入力診断](0284-experiment-shaping-cold-steady-diagnostics.md)
