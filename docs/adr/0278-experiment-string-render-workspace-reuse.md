# ADR 0278: 文字列描画の作業領域を両エンジンで再利用する試行

Status: discarded

## 文脈

文字列描画の呼出間で作業領域を保持し、定常処理の確保と初期化を減らす効果を測る。
[root ADR 0272](0272-experiment-string-shape-plan-reuse.md) の試行は ShapePlan を再利用し、全行画像が HB+FT と一致した100字入力でサイクル比0.667を記録した。
同じ参照時間で0.50に達するには、sofel のサイクル数をさらに約25.04%減らす必要がある。
今回の変更による削減量と、HB+FT 側の作業領域再利用による参照時間の変化は未確認である。

## 調査した事項

試行用の `hb-ft-2x-string-plans` チェックアウトでは、`run_sofel_string_with_images_plans` が呼出ごとに `Scratch`、`Rasterizer`、`BgraImage`、`SofelLineCanvas`、`UnicodeBuffer` を構築する。
行の処理後には `GlyphBuffer::into_unicode()` でバッファを回収するが、その保持期間は一回の呼出までである。
HB+FT の `run_hb_ft_string_with_images` も呼出ごとに `HbBuffer` と `LineCanvas` を構築する。
これらは同チェックアウトの研究ハーネス `src/main.rs` の2040行、2237行、2270行で確認した。

両関数は入口で `RefCache::prepare_for_runs` を呼ぶ。
この関数は各 run の face に対して参照 FreeType のサイズ設定と HarfBuzz の変更通知を行うため、呼出全体の CPU カウンターには sofel 経路でも参照用の準備が含まれる。
`prepare_face` の995行から1022行、および両入口の2026行と2269行で確認した。
再利用版の既存プロファイルにも `FT_Request_Size` が4標本記録されている。

## 実装すること

直接ラスタライズと ShapePlan 再利用を組み合わせた隔離研究ハーネスに、両エンジンの呼出間作業領域を追加する。
sofel は現在の五つの作業オブジェクトを一つの workspace へ移し、HB+FT は現在の二つの作業オブジェクトを一つの workspace へ移す。
既存の face/font と計画の再利用は各エンジンで維持する。
呼出ごとに同じUTF-8入力を整形し、全グリフを描画して行画像を合成する。

各呼出の入口で論理的な入力長、出力長、行画像の有効状態、および処理統計を初期状態へ戻す。
確保済み容量と既存の正当なキャッシュを保持し、フォントやサイズの切替時には既存APIの無効化規則に従う。
空入力やエラーの後にも前回の画像を返さないことを確かめる。

準備の測定範囲は両エンジンで対称に定める。
新しい経路では、sofel 呼出は自身の計画と必要な autohint 領域だけを準備し、HB+FT 呼出は自身の face/font と必要なサイズ設定だけを準備する。
固定 ppem の warm 呼出では既に満たす設定を再実行する必要を各エンジンで確認し、サイズや face が変わる呼出では必要な再設定費をその呼出へ含める。
初回構築費は cold に含め、固定条件を外した切替費も別に報告する。

測定範囲の補正と workspace 再利用の効果を独立に比較する。
旧来の共有 `prepare_for_runs` を含む経路を legacy として記録し、各エンジン自身の準備だけを行う一回限りの作業領域を補正対照とする。
補正対照と workspace 再利用経路を同じ準備規則で比較する。
sofel と HB+FT の各側で legacy 対補正対照、補正対照対再利用の比を記録し、両側の再利用経路どうしの比も示す。

保持容量は各呼出後の作業領域別に報告する。
Rust の `Vec` は要素数と capacity に要素サイズを掛けた値を区別し、固定配列、C側キャンバスの確保容量、計画と face/font の保持分を別項目にする。
既存APIから正確な内訳を取得できない領域は未取得と記し、取得できた部分合計とプロセスのピークメモリを併記する。
本試行は測定された保持量を評価材料とし、恒久的なメモリ予算の策定は後続の判断とする。

## 試行範囲

本試行の変更対象は研究ハーネスの所有期間と準備の分担である。
フォント別 workspace、追加のグリフキャッシュ、およびライブラリの公開APIへの採用は後段の検討事項とする。

## 型とデータ構造

研究ハーネス内に次の所有型を置く。
`UnicodeBuffer` は shaping 呼出へ所有権を渡し、返った `GlyphBuffer` から回収するため `Option` で保持する。

```rust
struct SofelStringWorkspace {
    scratch: Scratch,
    raster: Rasterizer,
    image: BgraImage,
    canvas: SofelLineCanvas,
    unicode: Option<UnicodeBuffer>,
}

struct HbFtStringWorkspace {
    buffer: HbBuffer,
    canvas: LineCanvas,
}
```

workspace は既存の生存中の `Corpus` と各エンジンのセッションに束縛する。
キャッシュされたフォント参照より先に `Corpus` を破棄できない所有関係を維持し、別の `Corpus` では新しいセッションを構築する。
計画と face/font の所有先は既存のセッションとし、workspace の容量集計と分けて報告する。

## 計測の契約

cold はフォントのバイト列が同じ条件で利用可能になった後、空のエンジンセッションを作成する直前から、最初の全行画像が完成するまでとする。
face/font、計画、サイズ設定、workspace の構築をこの範囲へ含める。
共通のコーパス生成と入力ファイル読込は別に時間を記録する。
既存 `Corpus` が保持済みの sofel `Font` と `Outlines` の準備状態も事前条件として記録し、その構築費は別項目に示す。
この cold の範囲は研究ハーネスの描画セッションであると明記する。

warm は同じ入力と設定で各経路を一度実行した後の呼出全体とする。
初期化済みの長寿命 face/font と計画を条件として明記し、毎回の入力設定、状態のリセット、shaping、全グリフ描画、合成を測定範囲へ含める。
新規フォントやサイズ変更を含む呼出を定常 warm と混ぜず、切替ケースとして記録する。
CPUサイクル数、命令数、経過時間を同じ範囲で取得し、順序を交替させて5回以上反復する。

## 不変条件

- I1: 各エンジンの補正対照と再利用経路は、同じ入力に対して行ごとの画像の有無、寸法、全画素、および描画統計が一致する。
- I2: 再利用経路は各呼出の入力に対して shaping と全グリフの描画と合成を実行し、空入力、サイズ切替、フォント切替、およびエラー後も一回限りの作業領域と同じ結果を返す。
- I3: sofel の補正経路と再利用経路では参照FT/HBの準備呼出回数が0であり、HB+FT の対応経路では sofel の準備呼出回数が0である。
- I4: cold と warm の準備範囲、初回の保持容量、および反復後の保持容量を各エンジンについて記録する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空の runs、空文字列 | 新しい画像を捏造せず、前回の画像と統計を持ち越さない | I1, I2 |
| 同じ入力を二回 | 全行画像が一致し、二回目は既存容量を再利用する | I1, I2, I4 |
| 長い入力の後に短い入力 | 有効な長さだけを出力し、末尾の古い画素を含めない | I1, I2 |
| 別face、別ppemへの切替と元への復帰 | 各設定の一回限りの経路と一致し、必要な準備を各側が行う | I1, I2, I3 |
| エラーを含むrunの後に正常run | エラー数と正常runの全画素が補正対照と一致する | I1, I2 |
| 新しいCorpus | 新しいセッションのcoldとして構築費を記録する | I2, I4 |

## 受けいれ条件

- A1: 各側の legacy、補正対照、cold再利用、warm再利用の全行画像と描画統計が固定入力で一致する。
- A2: 100、1,000、10,000字の固定シードについて、各側の前後比と両側の比、cold費、warm費、切替費、保持容量、プロファイルを記録する。
- A3: HB+FT との性能達成判定には全runの画像が一致した入力を使い、相違した入力の件数と原因の確認状況を併記する。
- A4: 成功と失敗の両方を `docs/research/` の試行履歴へ追記し、性能のスナップショットを `docs/benchmarks/` へ保存する。

## テスト設計

検証用の `root_adr0278_i1_i2_workspace_outputs` は境界入力の表を各エンジンへ適用し、行ごとの `LineRecord` を全件比較する。
`root_adr0278_i3_engine_preparation_isolation` は準備関数の呼出回数を検証時だけ数え、他エンジンの準備が0回であることを確認する。
`root_adr0278_i4_a2_measurement_scope` は各計測行にモード、準備範囲、反復番号、入力シード、ppem、および容量の取得可否が付くことを確認する。

既存の行画像取得と交互CPU計測の仕組みを使用し、計測前後で同じ入力列と参照バージョンを固定する。
参照は HarfBuzz `3df40d9b` と FreeType `37515cf5` とし、実行時に完全なコミットIDとコンパイラ設定を生ログへ記録する。
画素照合は計測外で行い、検証用の画像複製と準備呼出カウンターを性能計測へ混ぜない。
今回の最小試行で製品CLIを追加する判断は後続とし、研究実行コマンドと結果の保存先を試行記録へ残す。

## トレードオフ

作業領域の再利用は確保と再初期化を減らす一方、長い入力の後も大きな容量を保持する。
また、HB+FT 側も再利用で速くなる可能性があるため、sofel 単体の前後比と両側の性能比を別々に評価する。
準備範囲の補正だけによる改善も独立に記録することで、実装の効果と測定契約の変更を判別できる。

## 参考文献

- [root ADR 0272](0272-experiment-string-shape-plan-reuse.md)
- [root ADR 0268](0268-experiment-hb-ft-string-pixel-check.md)
- [root ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- `docs/benchmarks/2026-12-30-hb-ft-2x-string-shape-plan-reuse.md` の表と計測条件。
- `docs/benchmarks/2026-12-30-hb-ft-2x-verified-string-pixels.md` の全行画像照合結果。
- `docs/research/2026-12-30-hb-ft-2x/string-plan-reuse-trial.patch` の `run_sofel_string_with_images_plans` と `run_hb_ft_string_with_images`。
- `.worktrees/hb-ft-2x-string-plans/docs/research/2026-12-06-diverse-char-rendering/src/main.rs` の `RefCache::prepare_face`、`prepare_for_runs`、および作業領域の構築箇所。2026-12-30に確認。
- `docs/research/2026-12-30-hb-ft-2x/raw/string-plans-reuse-profile.txt` の `FT_Request_Size` と、同名 `.err` の採取条件。
