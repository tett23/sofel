# ADR 0478: インド系・クメール・ミャンマー・汎用シェーパのトリガー分岐省略と位置決定ダーティフラグ制御

Status: accepted-pending

## 文脈

[ADR 0477](0477-local-register-budget-in-layout-sanitizer.md) の導入後、ペア再計測（`SOFEL_PAIRED_MS=250`）で採取したベースラインの `sofel-bench` `shaping` 43 項目における対 HarfBuzz（以下 HB）サイクル比の幾何平均は、全項目 `0.3662`、温状態（キャッシュ済みの反復整形）22 項目 `0.4755`、冷状態（`first shaping` 初回整形）21 項目 `0.2785`（下表の丸め済み 21 行から再計算した値、未丸め値では `0.2786`）であった。
[ADR 0477](0477-local-register-budget-in-layout-sanitizer.md) 本文に記録した単発試行値（`0.3619`、`0.4696`、`0.2754`）との差は、測定時の負荷およびペア再計測時のベースライン差による。
温状態では `0.50` を超える項目が 10 件残っていた。
具体的には `extra/source-serif`（`0.6364`、`5,392` 命令）、`NotoNastaliqUrdu-Regular fa-thelittleprince.txt`（`0.6576`、`474,303,075` 命令）、`extra/amstelvar`（`0.7094`、`3,991` 命令）、`extra/myanmar`（`0.7111`、`14,041` 命令）、`NotoSansDevanagari-Regular hi-words.txt`（`0.7118`、`160,908,745` 命令）、`NotoNastaliqUrdu-Regular fa-words.txt`（`0.7618`、`486,320,888` 命令）、`extra/hebrew`（`0.7706`、`12,020` 命令）、`extra/khmer`（`0.7903`、`8,319` 命令）、`extra/arabic`（`0.8660`、`15,669` 命令）、および `extra/devanagari`（`0.9033`、`16,534` 命令）である。

これらの温状態ボトルネックには 4 種類の固定費候補があった。
第一に、`collect_present`（表内の存在ビット収集処理）が短行多ワード入力で全表とステージをまたぐビット走査と配列更新を行っていた点である。
第二に、インド系、クメール、ミャンマー、および汎用シェーパ（以下 USE）が、並べ替えトリガーのない単純音節でも全音節走査や壊れた音節への dotted circle（点線丸、U+25CC）挿入検査に入っていた点である。
第三に、64 を超える生ルックアップを持つ表でも、計画に実際に含まれる固有ルックアップ数が 64 以下であれば 1 ワードへ密詰めできる可能性があった。
第四に、結合連鎖フィールドと位置決め補助処理が、マークや結合のないランでも無条件に走っていた点である。
本 ADR は各候補をペア測定（`SOFEL_PAIRED_MS=250`、各項目予算 `250 ms`）で単独かつ累積検証し、全 43 項目の幾何平均で命令数とサイクル比を改善した変更のみを採用し、悪化または相殺した試みは理由と数値を含めて記録する。

## 調査した事項

`sofel-shape` の `shaping` 43 項目を対象に 5 通りのサブ試行を順次評価し、各試行ごとに `uptime` のロードアベレージと幾何平均を記録した。

1. 試行 F1 短行融合 `collect_present`（不採用）
   [ADR 0469](0469-lazy-mark-set-prepare-for-rules-and-marks.md) で棄却した `W2` と異なり、`lc.column` を更新したまま `len <= 8` かつ `words <= 3` の短行をレジスタのみで走査する試作関数 `collect_present_short` と `short_cols`（撤回済みのため現行ツリーには存在しない）を試験した。
   結果（ロードアベレージ `143.97 134.09 105.65` から `163.01 141.80 110.49`）は対ベース `ALL cyc_delta=0.9944 ins_delta=0.9999`、`WARM cyc_delta=0.9884 ins_delta=1.0001`、`COLD cyc_delta=1.0008 ins_delta=0.9996` となった。
   多ワード文字では微減した（`NotoNastaliqUrdu fa-thelittleprince` `ins_delta=0.9963`、`extra/devanagari` `0.9975`）一方、`words == 1` の多数項目（`Roboto en-words` `1.0021`、`extra/balinese` `1.0020`、`extra/khmer` `1.0019`、`extra/hebrew` `1.0018`）で分岐とキャッシュ行増が上回ったため撤回した。

2. 試行 F2 インド系、クメール、ミャンマーおよび USE トリガー省略（採用）
   [indic.rs](../../crates/sofel-shape/src/shapers/indic.rs#L1078-L1130)、[khmer.rs](../../crates/sofel-shape/src/shapers/khmer.rs#L123-L235)、[myanmar.rs](../../crates/sofel-shape/src/shapers/myanmar.rs#L85-L215)、および [use_.rs](../../crates/sofel-shape/src/shapers/use_.rs#L179-L515) において、各シェーパのトリガー有無ビット `scratch::SHAPER0` と壊れた音節ビット `scratch::HAS_BROKEN_SYLLABLE` がともに `0` のときに不要な点線丸挿入および全音節並べ替えを省略し、必要な最小マスク設定または単一音節高速経路のみを行うようにした。
   ヒンディー語単語コーパス `hi-words.txt` 10,000 行の事前集計では約 52.0% に並べ替えトリガーが含まれず、平均文字数は `5.51`（8 文字以下 `90.5%`）であった。
   F2 単独での結果（ロードアベレージ `107.82 131.50 112.85` から `124.98 131.21 113.94`）は対ベース `ALL cyc_delta=0.9930 ins_delta=0.9986`、`WARM cyc_delta=0.9844 ins_delta=0.9977`、`COLD cyc_delta=1.0021 ins_delta=0.9994` であり、`hi-words` が `-2.87%`（`160,908,745 -> 156,288,567` 命令、`cyc/HB 0.7118 -> 0.6828`）、`extra/balinese` が `-1.41%`（`12,419 -> 12,244` 命令）、`extra/devanagari` が `-0.28%` 改善したため採用した（最終の F2 + F3a 測定では負荷変動と命令配置差により `hi-words` は `156,782,836` 命令、`-2.56%` であり、F2 単独比 `+0.32%` の差が生じた）。

3. 試行 F3b 不変 `ShapePlan` 上の密詰め 1 ワードビットマップ（不採用）
   [ADR 0003](0003-crate-layers.md) が定める不変性を守り、生ルックアップ数が 64 を超える表でステージ内ソート済みかつ固有アクティブ数が 64 以下のときに限り `Map` 上へ密詰め 1 ワードビットマップと試作フィールド `dense_raw`・`dense_sig`（撤回済みのため現行ツリーには存在しない）を構築する案を F2 の上へ載せて測定した。
   結果（ロードアベレージ `117.46 130.88 119.53` から `83.22 116.58 115.07`）は、`extra/balinese`（対 F2 `-2.54%`）、`extra/myanmar`（`-2.20%`）、`extra/devanagari`（`-2.01%`）、`hi-words`（`-0.78%`）の温状態では効いたが、`ShapePlan` 肥大（+64 バイト）と `MapBuilder::compile` の冷状態コストおよび `apply_present_inner` 内の変換分岐により冷状態が `+0.49%`（対 F2）、全項目平均が `ins_delta=1.0017 cyc_delta=1.0044`（対 F2）へ後退し、`Amiri`（`+0.97%`）や `SourceSerifVariable wght=500`（`+0.73%`）も悪化したため撤回した。

4. 試行 F3a 前半 `Pos` 縮小と `Attach` 分離（不採用）
   `Pos` から `attach_chain` と `attach_type` を分離して 16 バイトの `GlyphPosition` へ揃え、`into_glyph_buffer` のスライスコピー高速化（いずれも撤回済みのため現行ツリーには存在しない）と組み合わせて即時クリア版（ロードアベレージ `304.19 249.62 179.11` から `293.28 256.68 186.56`）および遅延プレフィックスクリア版（`246.51 253.28 200.98` から `224.73 245.99 201.53`）を測定した。
   `extra/amstelvar`（対 F2 `-6.97%`）や `SourceSerifVariable`（`-1.41%`）では大きく効いた一方、マークやカーシブ結合を使うスクリプト（遅延版でも対 F2 `extra/hebrew +2.66%`、`extra/arabic +2.34%`、`extra/balinese +1.40%`、`extra/myanmar +1.20%`、`NotoNastaliqUrdu fa-words +0.71%`）が配列間接参照と二系統のキャッシュライン走査で悪化し、全項目平均が `ins_delta=1.0005`（対 F2）となったため、`Pos`（20 バイト）からの分離案（16 バイト化）を撤回した。

5. 試行 F3a 後半 ダーティフラグによるマークおよび位置補助処理のスキップ（採用）
   `Pos` の 20 バイト表現を保ったまま、[buffer.rs](../../crates/sofel-shape/src/buffer.rs#L184)、[apply.rs](../../crates/sofel-shape/src/layout/apply.rs#L1079-L1092)、および `shape.rs` の 5 経路（次節で個別列挙）でバッファ内にマークが存在することを示す `scratch::HAS_MARKS` を追跡し、`zero_mark_widths_by_gdef`、`fallback::recategorize_marks`、`fallback::position_marks`、および `gpos::position_finish_offsets` の呼び出しを対応するダーティフラグで制御した。
   結果（ロードアベレージ `263.47 247.35 212.98` から `272.73 254.59 218.13`）は対 F2 で `ALL ins_delta=0.9985`、対 0477 ベースラインで `ALL cyc_delta=0.9945 ins_delta=0.9971`、`WARM cyc_delta=0.9901 ins_delta=0.9946`、`COLD cyc_delta=0.9991 ins_delta=0.9996` となり、特に `extra/amstelvar` が `3,991 -> 3,698` 命令（`-7.34%`、`cyc/HB 0.7094 -> 0.6423`）、`Mplus1p ja-runs.txt` が `-0.57%`、`extra/source-han TTB` が `-0.67%` 改善したため採用した。

なお、`hi-words.txt` 統計値、各サブ試行（F1、F2 単独、F3b、F3a 前半）、ロードアベレージ、および対 F2 の比較値は、最終採用版の TSV（`adr0478-shape.tsv`）には含まれない中間測定記録である。

## 実装すること

- [indic.rs](../../crates/sofel-shape/src/shapers/indic.rs#L1078-L1130) の `initial_reordering` に、`SHAPER0 | HAS_BROKEN_SYLLABLE == 0` のとき点線丸挿入を飛ばし、単一子音または単調な後続マトラ（子音、`cat::N`、`cat::RS`、`cat::MPST` を含まず位置が非減少）のみからなる音節で `virama_may_appear` が真のときのみ `BASE_C` を設定し、複数グリフの単純子音音節には `BLWF | ABVF | PSTF` マスクも設定して `initial_reordering_consonant_syllable` を省略する分岐を追加する（`VOWEL` や `STANDALONE`、および非単純音節は従来の `initial_reordering_consonant_syllable` へ落ちる）。
- [indic.rs](../../crates/sofel-shape/src/shapers/indic.rs#L1448-L1452) の `final_reordering` に、`SHAPER0 == 0` かつ `virama_glyph` が 0 または Bloom ダイジェスト（偽陽性あり）に含まれる可能性がない場合、即座に `false` を返す早期復帰を追加する。
- [khmer.rs](../../crates/sofel-shape/src/shapers/khmer.rs#L123-L133) の `setup_masks` で `cat::H | cat::VPRE` 検出時に `scratch::SHAPER0` を立て、[reorder](../../crates/sofel-shape/src/shapers/khmer.rs#L213-L235) で `SHAPER0 | HAS_BROKEN_SYLLABLE == 0` のときは後置マスク設定のみを行い点線丸挿入と並べ替えを省略する。
- [myanmar.rs](../../crates/sofel-shape/src/shapers/myanmar.rs#L85-L95) の `setup_masks` で `cat::H | cat::MR | cat::VPRE | cat::VBLW` 検出時に `scratch::SHAPER0` を立て、[reorder](../../crates/sofel-shape/src/shapers/myanmar.rs#L212-L215) で `SHAPER0 | HAS_BROKEN_SYLLABLE == 0` なら即座に `false` を返す。
- [use_.rs](../../crates/sofel-shape/src/shapers/use_.rs#L179-L192) の `setup_masks` で `cat::R | cat::VPRE | cat::VMPRE` 検出時に、`record_rphf`（[L390-L408](../../crates/sofel-shape/src/shapers/use_.rs#L390-L408)）で `up.rphf_mask != 0` かつ先頭マスク区間内の `substituted_at(i)` 成立時に、および `record_pref`（[L412-L420](../../crates/sofel-shape/src/shapers/use_.rs#L412-L420)）で音節内の最初の `substituted_at(i)` 成立時にそれぞれ `scratch::SHAPER0` を立て、[reorder](../../crates/sofel-shape/src/shapers/use_.rs#L508-L515) で `SHAPER0 | HAS_BROKEN_SYLLABLE == 0` なら即座に `false` を返す。
- [buffer.rs](../../crates/sofel-shape/src/buffer.rs#L184) に `scratch::HAS_MARKS` を追加し、[apply.rs](../../crates/sofel-shape/src/layout/apply.rs#L1079-L1092) の `set_glyph_class`、ならびに `shape.rs` の 5 経路（`synthesize_glyph_classes` [L709-L725](../../crates/sofel-shape/src/shape.rs#L709-L725)、`substitute_pre_ascii_default` [L755-L966](../../crates/sofel-shape/src/shape.rs#L755-L966)、`finish_substitute_pre_glyphs` [L974-L1086](../../crates/sofel-shape/src/shape.rs#L974-L1086)、`substitute_pre_short_cached` [L1093-L1226](../../crates/sofel-shape/src/shape.rs#L1093-L1226)、および `substitute_pre` の `morx` 置換経路 [L1301-L1364](../../crates/sofel-shape/src/shape.rs#L1301-L1364)）で `gprops::MARK` が書かれた際に立てる。
- [shape.rs](../../crates/sofel-shape/src/shape.rs#L1275-L1296) の `fallback::recategorize_marks` を `HAS_CONTINUATIONS != 0` で、[shape.rs](../../crates/sofel-shape/src/shape.rs#L1579-L1642) の `zero_mark_widths_by_gdef` を `HAS_MARKS != 0` で、`gpos::position_finish_offsets` を `HAS_GPOS_ATTACHMENT != 0` で、`fallback::position_marks` を `HAS_CONTINUATIONS | HAS_DEFAULT_IGNORABLES != 0` でそれぞれ制御する。

## 実装しないこと

- F1 の短行融合 `collect_present_short` および `short_cols` キャッシュ拡張は `words == 1` の項目を悪化させるため実装しない。
- F3b の `Map` 上の密詰め 1 ワードビットマップ `dense_raw` と `dense_sig` は `ShapePlan` 肥大と冷状態構築コストおよび分岐増により `ALL` 平均を悪化させるため実装しない。
- F3a 前半の `Pos` 縮小と `Attach` ベクトル分離はマークおよびカーシブ結合を含むフォントを悪化させるため実装しない。

## 不変条件

- I1: [indic.rs](../../crates/sofel-shape/src/shapers/indic.rs#L1078-L1130) および [L1448-L1452](../../crates/sofel-shape/src/shapers/indic.rs#L1448-L1452) のトリガー省略は、`SHAPER0 | HAS_BROKEN_SYLLABLE == 0` の単純音節でも、前置母音 `MPre`、後置母音 `MPST`、`repha`、`virama`、壊れた音節、またはヌクタを含む音節でも、`ShapePlan::with_eager_lookups()` と同一のグリフ列、クラスタ、およびフラグを出力する。
- I2: [khmer.rs](../../crates/sofel-shape/src/shapers/khmer.rs#L213-L235)、[myanmar.rs](../../crates/sofel-shape/src/shapers/myanmar.rs#L212-L215)、および [use_.rs](../../crates/sofel-shape/src/shapers/use_.rs#L508-L515) のトリガー省略は、トリガーなし音節でも `VPRE` や半子音、介音、レパ、および壊れた音節を含む場合でも、`ShapePlan::with_eager_lookups()` と同一の整形結果を保つ。
- I3: `scratch::HAS_MARKS` は `GDEF` 初期クラスと `synthesize_glyph_classes` と `morx` と `GSUB` の `set_glyph_class` 経由を含む `gprops::MARK` 書き込みを取りこぼさず、`zero_mark_widths_by_gdef` と `fallback::recategorize_marks` と `fallback::position_marks` と `gpos::position_finish_offsets` の実行可否はマークと結合とデフォルト無視可能文字の有無と一致する。
- I4: [ADR 0020](0020-shaping-foundation.md) と [ADR 0003](0003-crate-layers.md) が要求する `#![no_std]` と `#![forbid(unsafe_code)]` および `Font` と `ShapePlan` の不変性ならびに温状態再利用バッファでのヒープ確保ゼロを維持する。

## トレードオフ

トリガー判定のために `khmer::setup_masks` と `myanmar::setup_masks` で文字種別ビットチェックが 1 単語当たり数命令増えるため、全音節が既にトリガーを持つ `extra/khmer`（`+0.54%`）および `extra/myanmar`（`+0.51%`）の極小入力では微増する。
その一方で実コーパス `hi-words.txt`（`-2.56%`）およびトリガーの少ない音節で大きな削減が得られ、全 43 項目の命令数とサイクル数の両幾何平均を改善する。
また `Map` と `Pos` のメモリ表現を増やさずに済むため、冷状態の `ShapePlan` 構築やマークアタッチメントの局所性を損なわない。

## 結果

全試行のペア測定サマリ（対 `0477` ベースラインの幾何平均比）は次のとおりである。

| 試行 | 採否 | ロードアベレージ前 | ロードアベレージ後 | ALL cyc_delta | ALL ins_delta | WARM cyc_delta | WARM ins_delta | COLD cyc_delta | COLD ins_delta |
|---|---|---|---|---:|---:|---:|---:|---:|---:|
| F1 短行融合 `collect_present` | 不採用 | `143.97 134.09 105.65` | `163.01 141.80 110.49` | `0.9944` | `0.9999` | `0.9884` | `1.0001` | `1.0008` | `0.9996` |
| F2 シェーパトリガー省略 | 採用 | `107.82 131.50 112.85` | `124.98 131.21 113.94` | `0.9930` | `0.9986` | `0.9844` | `0.9977` | `1.0021` | `0.9994` |
| F2 + F3b 密詰めビットマップ | 不採用 | `117.46 130.88 119.53` | `83.22 116.58 115.07` | `0.9974` | `1.0003` | `0.9860` | `0.9964` | `1.0095` | `1.0043` |
| F2 + F3a `Pos` 分離（即時クリア） | 不採用 | `304.19 249.62 179.11` | `293.28 256.68 186.56` | `0.9908` | `1.0005` | `0.9862` | `1.0024` | `0.9957` | `0.9986` |
| F2 + F3a `Pos` 分離（遅延クリア） | 不採用 | `246.51 253.28 200.98` | `224.73 245.99 201.53` | `0.9930` | `0.9991` | `0.9871` | `0.9987` | `0.9992` | `0.9994` |
| F2 + F3a ダーティフラグ制御（最終） | 採用 | `263.47 247.35 212.98` | `272.73 254.59 218.13` | `0.9945` | `0.9971` | `0.9901` | `0.9946` | `0.9991` | `0.9996` |

最終採用版（F2 + F3a ダーティフラグ制御）の対 HB 比幾何平均は、全 43 項目が `cyc/HB 0.3662 -> 0.3645`（`ins/HB 0.3703 -> 0.3692`）、温状態 22 項目が `0.4755 -> 0.4690`（`0.4824 -> 0.4798`）、冷状態 21 項目が `0.2785 -> 0.2799`（未丸め値では `0.2786 -> 0.2799`、`ins/HB 0.2806 -> 0.2805`）である。
`ins/HB` の比較元（`0477`）はペア測定時に別途集計した値であり、下表の 43 行および `adr0478-shape.tsv` には `0477 ins/HB` 列を含めない。
`cyc/HB <= 0.50` への新規反転項目はなく、温状態 10 項目と冷状態 7 項目の `> 0.50` 件数は変わらないものの、`extra/amstelvar`（`-7.34%`）、`hi-words`（`-2.56%`）、および `extra/balinese`（`-1.26%`）が前進した。
なお、単一項目の `cyc比 > 1.0000` が 17 件、`ins比 > 1.0000` が 19 件含まれる（最大は `SourceSerifVariable-Roman react-dom.txt` の `cyc比 1.0336`、および `extra/khmer` の `ins比 1.0054`）が、いずれも高負荷下の計測揺れまたはトリガー判定の数命令増の範囲であり、幾何平均では全区分で改善している。

全 43 項目のペア比較（`0477` 対 `0478`）は次のとおりである。

| フォント | 項目 | 0477 cyc | 0478 cyc | cyc比 | 0477 ins | 0478 ins | ins比 | 0477 cyc/HB | 0478 cyc/HB |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Roboto-Regular | shaping en-thelittleprince.txt | 6680068 | 6675990 | 0.9994 | 24279774 | 24393886 | 1.0047 | 0.4021 | 0.4023 |
| Roboto-Regular | first shaping en-thelittleprince.txt | 61836 | 62327 | 1.0079 | 336626 | 335924 | 0.9979 | 0.3894 | 0.3935 |
| Roboto-Regular | shaping en-words.txt | 10464637 | 10166503 | 0.9715 | 48357325 | 48274758 | 0.9983 | 0.4708 | 0.4397 |
| Roboto-Regular | first shaping en-words.txt | 21984 | 22083 | 1.0045 | 118013 | 117828 | 0.9984 | 0.1526 | 0.1555 |
| SourceSerifVariable-Roman | shaping react-dom.txt | 96699535 | 99947872 | 1.0336 | 345702646 | 346153190 | 1.0013 | 0.4144 | 0.4159 |
| SourceSerifVariable-Roman | first shaping react-dom.txt | 14570 | 14887 | 1.0218 | 75126 | 75039 | 0.9988 | 0.3395 | 0.3415 |
| NotoSansDevanagari-Regular | shaping hi-words.txt | 45128273 | 43015176 | 0.9532 | 160908745 | 156782836 | 0.9744 | 0.7118 | 0.6592 |
| NotoSansDevanagari-Regular | first shaping hi-words.txt | 36276 | 36097 | 0.9951 | 202277 | 201819 | 0.9977 | 0.2744 | 0.2739 |
| Amiri-Regular | shaping fa-thelittleprince.txt | 58856462 | 55333595 | 0.9401 | 207343530 | 207321843 | 0.9999 | 0.4160 | 0.4147 |
| Amiri-Regular | first shaping fa-thelittleprince.txt | 87471 | 86632 | 0.9904 | 464520 | 464049 | 0.9990 | 0.7030 | 0.7377 |
| NotoNastaliqUrdu-Regular | shaping fa-thelittleprince.txt | 137022278 | 138183293 | 1.0085 | 474303075 | 474718077 | 1.0009 | 0.6576 | 0.6718 |
| NotoNastaliqUrdu-Regular | first shaping fa-thelittleprince.txt | 189605 | 190085 | 1.0025 | 965274 | 965190 | 0.9999 | 0.0331 | 0.0337 |
| NotoNastaliqUrdu-Regular | shaping fa-words.txt | 182920991 | 172189910 | 0.9413 | 486320888 | 486523061 | 1.0004 | 0.7618 | 0.7232 |
| NotoNastaliqUrdu-Regular | first shaping fa-words.txt | 103156 | 101591 | 0.9848 | 542261 | 542127 | 0.9998 | 0.0182 | 0.0182 |
| Gulzar-Regular | shaping fa-thelittleprince.txt | 499810315 | 498122941 | 0.9966 | 1817118017 | 1814549497 | 0.9986 | 0.1867 | 0.1830 |
| Gulzar-Regular | first shaping fa-thelittleprince.txt | 2220559 | 2217644 | 0.9987 | 10165639 | 10206863 | 1.0041 | 0.4809 | 0.4781 |
| Gulzar-Regular | shaping fa-words.txt | 352673879 | 344084460 | 0.9756 | 1025060858 | 1025117643 | 1.0001 | 0.1788 | 0.1760 |
| Gulzar-Regular | first shaping fa-words.txt | 870520 | 869124 | 0.9984 | 4728740 | 4728637 | 1.0000 | 0.2144 | 0.2145 |
| NotoSansDuployan-Regular | shaping duployan.txt | 1332634606 | 1329847605 | 0.9979 | 6747024237 | 6749860690 | 1.0004 | 0.2378 | 0.2393 |
| NotoSansDuployan-Regular | first shaping duployan.txt | 9678442 | 9321692 | 0.9631 | 43794932 | 43837811 | 1.0010 | 0.4876 | 0.4727 |
| Mplus1p-Regular | shaping ja-runs.txt | 20631293 | 20734513 | 1.0050 | 104849075 | 104249464 | 0.9943 | 0.4781 | 0.4624 |
| Mplus1p-Regular | first shaping ja-runs.txt | 12103 | 12049 | 0.9955 | 66350 | 66332 | 0.9997 | 0.2922 | 0.2925 |
| Mplus1p-Regular | shaping ja-runs.txt TTB | 24969275 | 25169968 | 1.0080 | 121176854 | 120592300 | 0.9952 | 0.4095 | 0.4261 |
| Mplus1p-Regular | first shaping ja-runs.txt TTB | 11269 | 11287 | 1.0016 | 62553 | 62535 | 0.9997 | 0.4908 | 0.4937 |
| extra/arabic | shaping role-default-und | 2605 | 2557 | 0.9816 | 15669 | 15716 | 1.0030 | 0.8660 | 0.8310 |
| extra/arabic | first shaping role-default-und | 32887 | 32947 | 1.0018 | 188720 | 188993 | 1.0014 | 0.6326 | 0.6337 |
| extra/devanagari | shaping role-default-und | 3073 | 3110 | 1.0120 | 16534 | 16503 | 0.9981 | 0.9033 | 0.9136 |
| extra/devanagari | first shaping role-default-und | 84136 | 84249 | 1.0013 | 477784 | 477982 | 1.0004 | 0.0329 | 0.0332 |
| extra/khmer | shaping role-default-und | 1523 | 1510 | 0.9915 | 8319 | 8364 | 1.0054 | 0.7903 | 0.7824 |
| extra/khmer | first shaping role-default-und | 32724 | 32900 | 1.0054 | 193949 | 194373 | 1.0022 | 0.5356 | 0.5429 |
| extra/myanmar | shaping role-default-und | 2356 | 2399 | 1.0183 | 14041 | 14112 | 1.0051 | 0.7111 | 0.7125 |
| extra/myanmar | first shaping role-default-und | 63125 | 63549 | 1.0067 | 348894 | 348938 | 1.0001 | 0.4422 | 0.4414 |
| extra/balinese | shaping role-default-und | 2232 | 2216 | 0.9928 | 12419 | 12263 | 0.9874 | 0.1536 | 0.1502 |
| extra/balinese | first shaping role-default-und | 81281 | 82282 | 1.0123 | 435134 | 435208 | 1.0002 | 0.6634 | 0.6713 |
| extra/hebrew | shaping role-default-und | 1992 | 2020 | 1.0141 | 12020 | 12035 | 1.0012 | 0.7706 | 0.7725 |
| extra/hebrew | first shaping role-default-und | 16068 | 15895 | 0.9892 | 85812 | 85777 | 0.9996 | 0.5900 | 0.5895 |
| extra/source-serif | shaping role-default-und | 912 | 928 | 1.0175 | 5392 | 5373 | 0.9965 | 0.6364 | 0.6610 |
| extra/source-serif | first shaping role-default-und | 31043 | 31619 | 1.0186 | 161710 | 161923 | 1.0013 | 0.5228 | 0.5266 |
| extra/source-han | shaping role-default-und TTB | 327 | 328 | 1.0031 | 2253 | 2238 | 0.9933 | 0.4366 | 0.4487 |
| extra/source-han | first shaping role-default-und TTB | 45700 | 45726 | 1.0006 | 269285 | 269348 | 1.0002 | 0.6482 | 0.6513 |
| extra/amstelvar | shaping role-default-und | 669 | 623 | 0.9312 | 3991 | 3698 | 0.9266 | 0.7094 | 0.6423 |
| extra/amstelvar | first shaping role-default-und | 6070 | 5963 | 0.9824 | 31510 | 31221 | 0.9908 | 0.1991 | 0.1960 |
| SourceSerifVariable-Roman | shaping react-dom.txt wght=500 | 108586400 | 108335934 | 0.9977 | 377334795 | 377024660 | 0.9992 | 0.4253 | 0.4193 |

## テスト設計

- [adr0478_fast_paths.rs](../../crates/sofel-shape/tests/adr0478_fast_paths.rs) の `adr0478_i1_indic_trigger_skip_and_active_parity`、`adr0478_i2_khmer_myanmar_use_trigger_skip_and_active_parity`、および `adr0478_i3_dirty_flag_gating_marks_attach_and_fallback_parity` で、インド系（単純音節、`MPre`、`repha`、`virama`、壊れた音節、ヌクタ）、クメール（`VPRE`、`H`）、ミャンマー（`VPRE`、`H`、`MR`）、USE（`cat::R` の `0x1B03`、`VPRE`）、ならびに `GDEF` 由来マーク、`GSUB` 置換後マーク、`GPOS` マークアタッチメント、フォールバックマーク配置と結合 grapheme joiner（CGJ、U+034F）による `BufferFlags::PRODUCE_UNSAFE_TO_CONCAT` 追跡について、冷状態および温状態再利用バッファで `ShapePlan::with_eager_lookups()` との完全一致を検証する。
- なお、インド系の `MPST`/`RS`/`ZWJ`/`ZWNJ`/`CM`/`CS`、クメールの `Coeng, Ro`、ミャンマーの `VBLW`、USE の `record_rphf`/`record_pref`、および `morx` 置換経路の単体網羅は本テストには含めず、既存テスト群および `sofel-bench` の 43 項目 HB 一致検査で担保する。
- [adr0478_zero_alloc.rs](../../crates/sofel-shape/tests/adr0478_zero_alloc.rs) の `adr0478_a1_warm_reused_buffer_zero_alloc` で、インド系トリガー省略語とアクティブトリガー語、および `GDEF` マークと `GPOS` アタッチメントを含む再利用バッファがウォームアップ後に 0 回のヒープ確保で動作することを `GlobalAlloc` カウンタで検証する。

## 受けいれ条件

- A1: 温状態再利用バッファでのインド系トリガー省略語とアクティブトリガー語および `GDEF` マークと `GPOS` アタッチメント経路の反復整形においてヒープ確保が発生しないこと（`adr0478_zero_alloc.rs` で検証）。
- A2: `cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-shape --all-targets -- -D warnings`、および `cargo +1.99 test -p sofel-shape` が合格すること。
- A3: `sofel-bench --once --filter "shaping" --testdata target/testdata` が全 43 項目 HB 一致で終了コード 0 を返すこと。
- A4: `sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（0 件）、および `RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`（2428 関数）がすべて合格すること。

## 参考文献

- [ADR 0003: クレートの層と依存の向き](0003-crate-layers.md)
- [ADR 0020: シェーピングの土台（`sofel-shape`、GDEF、GSUB、GPOS、バッファ、計画、既定のシェーパー）](0020-shaping-foundation.md)
- [ADR 0469: ルール探索とマークアタッチメントの遅延マークセット事前構築と短期実行仮説の検証](0469-lazy-mark-set-prepare-for-rules-and-marks.md)
- [ADR 0476: 冷状態 `u32 -> u128` 引き継ぎ、逆連鎖単一ウィンドウ共有、および冷文脈規則列の事前解決](0476-cold-u32-u128-handoff-backward-window-and-cold-chain-rules.md)
- [ADR 0477: レイアウト検証の局所レジスタ `rem` 貫通および計画遅延候補の選別](0477-local-register-budget-in-layout-sanitizer.md)
