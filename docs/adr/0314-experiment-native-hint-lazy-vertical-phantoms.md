# ADR 0314: native hint の不要な縦 phantom 計算を単独試行する

Status: proposed

## 文脈

先行 N5 は、縦 phantom を読み得る glyph program がない場合に縦 metrics 計算を省く試作である。
異なる最適化を合わせた作業コピーで測られているため、固定基準への N5 単独移植を行い、正確性と寄与を再測定する。

## 調査した事項

`git show e6df0f66:bench/2x/notes/raster.md` の 111～123 行には N5 の対象と検査が記録されている。
10 項目の native hint の FreeType 比は幾何平均 1.149 から 0.684、命令のない四書体の自前サイクル比は 0.48～0.65 と報告された。
これは outline の `40085942` 系を合わせた作業コピー上の二回の最短値であり、`675e3109` 上の単独効果ではない。
同記録には別の最終作業ツリーの native hint 比 1.48 もあり、これを N5 の値と混ぜない。
今回の検索では対応する `hmerged` と `n5m` の TSV を `/private/tmp/claude/sofel-2x/out` から確認できず、先行数値は再計算できていない。

`git merge-base 675e3109 e6df0f66` は `675e3109782d29f0db47f118dece6a49d43219f4`、`git merge-base 675e3109 40085942` は `a515a0bdcad25b572f9675c4c1efdd41e072fbde` だった。
したがって outline 系のコードを基準の単純な後続版と扱わない。
現存差分 `/private/tmp/claude/sofel-2x/notes/raster-N5.patch` は `lib.rs` に horizontal phantom 計算、必要性の再帰伝播、simple の重複計算回避を追加する。
差分には整形変更もあり、無関係の hunk は移植しない。

固定基準の `load_glyph` と `load_simple` は native hint の phantom を重ねて求める経路を持つ。
複合 glyph は子の phantom を保存し、USE_MY_METRICS に応じて採用または復元し、その後に親の命令を実行する。
現在の公開 outline 結果への metrics 反映は左右 phantom を使うが、命令と variation は四点を使うため、単に子の命令が空という条件では縦を省けない。

## 実装すること

基準を `675e3109` に固定し、N5 の意味上必要な `sofel-outline/src/lib.rs` の差分だけを移植する。
移植前に元 patch と基準の対応表、適用後の全差分とハッシュを保存する。
outline 最適化、native VM 最適化、raster 最適化を暗黙の前提にしない。
依存が見つかった場合は単独試行を中断し、依存を記録する。

最小の適用範囲は、既存 `ctx.is_default()` が成立する native hint 経路とする。
祖先と現在の glyph のいずれにも非空命令がないと確定した場合だけ縦 phantom を省き、左右二点は既存式で求める。
非空命令は実際に縦を読むか解析せず、必ず四点を求める。
祖先が四点を必要とする状態を再帰引数で各子へ伝え、子の非空命令はその子と配下だけを保守的な経路にする。
USE_MY_METRICS の採用、復元、component transform と offset の既存順序を変えない。

composite の命令範囲は一度取得して必要性判定に使い、結果を保持して既存の実行位置で消費する。
範囲取得の失敗は省略可とみなさず、従来と同じ位置で同じエラーへ変換する。
simple の重複 phantom 計算を除く場合も、pp1_x、overlap、phantom 初期化、出力の更新を落とさない。
不明な場合は既存の四点計算へ戻す。

## 実装しないこと

非 default variation、空 glyph の variation 処理、CFF/CFF2、autofit の処理は変更しない。
命令列の読取り解析、VM の制限、タイムアウト基準、metrics の公開契約を変更しない。
先行の 0.684 を今回の達成値として使わない。
本提案の起案時は新規ビルド、target の複製、参照ツールの取得を行わない。

## 不変条件

- I1: 同じ glyph と設定で全輪郭点、タグ、横縦の公開 metrics、配置、画像、エラーが対照と一致する。
- I2: 現在または祖先の命令が読み得る四点は対照と一致し、component の metrics 採用と復元を維持する。
- I3: 命令数、stack、再帰、呼出しと LOOPCALL の上限、エラーの優先順を変えない。
- I4: 適用外の variation、空 glyph、autofit、CFF/CFF2 は既存経路のままである。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 命令なし simple、命令あり simple | 同一結果と保守的な四点計算 | I1, I2 |
| 親だけ命令あり、子だけ命令あり、多段祖先、兄弟、USE_MY_METRICS 有無 | 必要性伝播と保存復元を照合 | I1, I2 |
| 不正な composite 命令範囲と不正な子の併存、深さ上限 | 同じエラー優先順と制限 | I3 |
| 空 glyph、非 default variation、gvar/HVAR/VVAR/MVAR を含むフォント | 適用外の不変と default 時の同等性 | I1, I4 |

## 受けいれ条件とテスト設計

A1 は `root_adr0314_i1_i2_*` で synthetic な祖先と子の組合せを作り、縦 phantom を明示的に読む親と子を含めて対照と照合する。
A2 は `root_adr0314_i3_i4_*` と既存の hint_slot、hint_selection、FreeType 適合、glyph_render_unchanged、TT 制限テストで検査する。
先行記録の時間上限失敗は高負荷下の未解決事項であり、今回の合格に置き換えず、通常負荷で改めて確認する。

A3 は既存 native hint 10 項目を固定し、normal の反復ロード・first load とフォント別に対照と試行を交互に三回以上測る。既存ベンチ入口に Light の native hint 項目はない。
同じ C ライブラリ、fat LTO、1 codegen unit、同じ入力と準備範囲を使い、cycles、instructions、時間、メモリを報告する。
命令ありとなしの代表入力で profiler を採り、縦 metrics と重複計算の減少を確認する。
load と raster の既存比較も同一出力で確認し、非適用項目を集計から消さない。
計時外の診断で省略回数と四点計算回数を保存し、性能版から診断を外す。

## トレードオフ

必要性判定と引数伝播が追加されるため、命令あり glyph の退行を含めて評価する。
先行 patch の適用範囲を default に絞るため、先行値の再現を保証しない。
成功と失敗、source drift、未確認事項は `docs/research/2026-12-30-hb-ft-2x/` に残し、計測スナップショットは `docs/benchmarks/` に新規保存する。

## 参考文献

- [outline と component 処理](../../crates/sofel-outline/src/lib.rs)
- `e6df0f66:bench/2x/notes/raster.md:111–123`。
- `/private/tmp/claude/sofel-2x/notes/raster-N5.patch`。
- 調査コマンド: `git show 675e3109:crates/sofel-outline/src/lib.rs`、`git merge-base`、`cat /private/tmp/claude/sofel-2x/notes/raster-N5.patch`。
