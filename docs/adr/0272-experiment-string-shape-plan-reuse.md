# ADR 0272: 文字列描画で ShapePlan を呼出間に再利用する試行

Status: proposed

## 文脈

HB+FT 文字列ベンチの strict counter は `run_sofel_string` 呼出全体を測る。既存の `cached_plan` 経路は呼出ごとに `ShapePlan` を組むため、反復計測で同じ face と segment properties に準備費を払い続ける。HB 側は生存中の face/font を cache しているため、sofel 側も同じ生存期間で比較する。

## 調査した事項

`docs/research/2026-12-06-diverse-char-rendering/src/main.rs` の `run_sofel_string_with_images` は関数内に plan の `HashMap` を作り、`cached_plan` のたびに runs から構築する。キーは face index と run の script tag であり、実際に `ShapePlan::new` に渡す方向、script、language の解決済み値を含まない。`run_hb_ft_string_with_images` は `RefCache` の FT face と HB font を参照する。既存の `--verify-hb-ft-strings` は行単位の画素を比較し、`--paired-hb-ft-strings` は固定 seed と交互順で測る。

## 実装すること

`675e3109` に direct-raster と HB+FT string-check の二つの patch を当てた隔離ハーネスに、同じ生存中の `Corpus` に束縛した `ShapePlan` cache を追加する。キーには face index、解決済み direction、script、language、および feature 列を含める。キーが変われば新しい plan を作る。現在の文字列描画の feature 列は空である。

旧経路と新経路を同じ固定 seed、同じ runs、同じ ppem で交互に実行し、各行の全画素、描画統計、画像の有無が一致することを確かめる。cold miss の `ShapePlan::new` 時間、warm hit 数、呼出全体の時間、CPU counter を分けて報告し、準備費を隠さない。既存の `--verify-hb-ft-strings` と `--paired-hb-ft-strings` は維持する。前後の profiler とベンチマークを `docs/research/` に記録する。

## 実装しないこと

sofel-shape のライブラリ、HB/FT 経路、ラスタ処理、既存の plan cache の振る舞いは変更しない。異なる `Corpus` に plan を再利用しない。

## 不変条件

- I1: 同じ生存中の `Corpus`、face、解決済み properties、feature 列の組では同一 plan を再利用し、組が異なれば新規作成する。
- I2: 旧経路と新経路の行ごとの全画素、画像形状、`ok`、fallback、errors、`pixel_sum`、`total_pixels` が一致する。
- I3: cold miss の準備費は `ShapePlan::new` の実時間として記録し、呼出全体の計測にも含める。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空の runs | cache は空、出力は同じ | I1, I2, I3 |
| 同一 face・properties の二回目 | hit が増え、画素一致 | I1, I2 |
| 異なる face・方向・script・language・feature | miss が増え、画素一致 | I1, I2 |
| 新しい Corpus | 新しい cache と plan を作り、旧 cache の流用を拒否する | I1 |

## 受けいれ条件

- A1: 隔離ハーネスのコンパイルが通り、固定 seed の各行が全画素一致する。
- A2: cold/warm の miss、hit、準備費、呼出時間、CPU counter を別に出力する。
- A3: 旧経路、新経路、HB+FT の paired 計測と profiler を同条件で記録し、改善しない結果も research に残す。

## テスト設計

`--verify-string-plan-reuse` は 100、1,000、10,000 runs の固定 seed を使用し、旧経路と cold/warm 新経路の `LineRecord` をすべて比較する。`--paired-string-plan-reuse` は旧経路、新経路、HB+FT を交互に反復し、cold と warm を区別して出力する。計測前の warm-up と計測範囲をログへ明記する。異なる properties と feature は cache のキーの限定テストで検査する。

## トレードオフ

生存中の Corpus に比例して plan が cache に残り、メモリを使う。cold call では cache 操作の費用が加わる。warm call の改善とこれらの費用を分けて評価する。

## 参考文献

- [root ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)
- `docs/research/2026-12-30-hb-ft-2x/direct-raster-trial.patch`
- `docs/research/2026-12-30-hb-ft-2x/hb-ft-string-check.patch`
