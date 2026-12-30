# ADR 0286: 訓練入力を固定して PGO の未学習入力への効果を測る試行

Status: discarded

## 文脈

ソースの最適化とは独立に、PGOによるコード生成の効果を検証する。
通常版とPGO版は固定コミット `675e3109`、Rust 1.100.1、fat LTO、1 codegen unitで比較する。
既存のHarfBuzzとFreeTypeのCライブラリを両版で共有する。

## 調査した事項

Rust 1.100.1のLLVMは23.1.5である。
指示者から、同toolchainの配布manifestにある公式llvm-toolsを一時領域へ取得し、xz_hashの照合が成功したと報告を受けた。
`/private/tmp/sofel-llvm-profdata-path` の実行ファイルへ `--version` を実行し、`23.1.5-rust-1.100.1-stable` を確認した。
既存toolchainへの導入や置き換えは行われていない。

基準コミットのベンチフィルターは部分文字列のORである。
`git show 675e3109:bench/src/main.rs` の182行以降は、`|` で分割し、font名またはitem名との部分一致を使う。
フィルター文字列だけでは厳密な入力集合を保証できないので、実際の選択行と入力ハッシュも固定する。

## 実装すること

通常版、profile生成版、profile使用版を別のtargetディレクトリへビルドする。
共通のRustフラグは `-C lto=fat -C codegen-units=1` とし、既存ベンチの共通ビルド設定を維持する。
生成版だけに絶対パスの `-C profile-generate=<raw-dir>`、使用版だけに `-C profile-use=<merged-profdata>` を追加する。
profile使用時は欠測や不一致の警告も保存し、入力データの取り違えを解消してから比較する。

訓練は次のフィルターで選択された既存ベンチ項目に固定する。
生成版を `--once --filter 'Roboto-Regular|SourceSansPro-Regular'` で実行し、同じ入力順を5回繰り返す。
訓練のフォント名はこの2名の完全一致に限定する。
訓練に使う文字列は既存shaping項目の `en-thelittleprince.txt` と `en-words.txt`、既存のcmap計測入力から選んだ `en-paragraph.txt` とする。

訓練の実行入口では、許可外のフォントとテキストをロードする前に除外する。
通常の入口は共通テキストとして `ja-runs.txt` を読む。厳密holdoutの Mplus1p も同じファイルを使うため、訓練専用入口でcmap等に渡す共通テキストを `en-paragraph.txt` に限定する。
2フォントのglyph、outline、rasterの既存計測関数を使い、許可したshaping入力を実行する。専用CFFの計測や他のフォントを開く入口は訓練から除く。
準備や正確性検査によるholdoutの先読みも訓練から除外する。
この入口の差分は訓練用に限定して保存し、評価バイナリのベンチ経路は両版で同じにする。

厳密holdoutは `--filter 'Gulzar-Regular|Mplus1p-Regular|SourceSerifVariable-Roman'` の実出力から、3名の完全一致行を選ぶ。
対象テキストは `fa-thelittleprince.txt`、`fa-words.txt`、`ja-runs.txt`、`react-dom.txt` とし、既存の縦組みとvariation項目も含む。
訓練集合とholdout集合のフォントblobおよびテキストのSHA-256が重複しないことを、profile生成前に確認する。
重複や不足を検出した場合は試行を止め、結果を見る前にsplitの訂正をresearchへ記録する。

全baseline評価は、訓練集合、厳密holdout、その他の三群へ分類する。
「その他」には訓練と同じテキストを別フォントで使う入力もあるため、未学習の独立集合と呼ばない。
HB+FTの固定文字列比較も別群にし、フォントとテキストの重複を報告する。
一度profileを固定した後は、評価結果を訓練の追加や重みの調整に使わない。

## CLI と記録

以下は実装時の呼び出し契約であり、起案時には実行しない。

```text
sofel-bench --once --filter 'Roboto-Regular|SourceSansPro-Regular'
llvm-profdata merge -o <absolute-output.profdata> <recorded-profraw-files...>
sofel-bench --filter 'Gulzar-Regular|Mplus1p-Regular|SourceSerifVariable-Roman'
```

訓練の各実行には別の出力ディレクトリと `LLVM_PROFILE_FILE` を使い、生成されたprofrawの実ファイル一覧を保存する。
merge対象は保存した一覧だけに限定し、過去のrawや評価由来のrawを混ぜない。
配布manifestの該当箇所、取得物のハッシュ照合ログ、profdataのバージョン、全コマンド、環境変数、ソース差分、Cライブラリのハッシュを記録する。

## 実装しないこと

PGO評価を目的としたアルゴリズム変更、target-cpuの追加変更、参照CライブラリのPGO化、計時範囲の変更は行わない。
生成版を性能評価に使わず、評価入力で再訓練しない。
既存の全出力一致条件と恒久的な性能予算を変更しない。

## 不変条件

- I1: 通常版とPGO版の全glyph情報、位置、全画像、成功または失敗は一致する。
- I2: 両版のコンパイラ、共通フラグ、ソース、Cライブラリ、入力、準備範囲は一致する。
- I3: profileは固定訓練集合だけから生成され、厳密holdoutのデータを含まない。
- I4: 訓練と評価の入力一覧、ハッシュ、profileファイルの由来を再現できる。

| 入力または状態 | 期待 | 不変条件 |
| --- | --- | --- |
| 訓練2フォントの全選択行 | 記録した集合だけがprofileへ入る | I3, I4 |
| holdout3フォントの全選択行 | 訓練とのblobとtextの重複がない | I3, I4 |
| 全baselineとHB+FT文字列 | 通常版とPGO版の全出力が一致する | I1, I2 |
| 古いraw、不足raw、merge警告 | 混入や欠測を検出して判定を保留する | I3, I4 |

## 受けいれ条件

- A1: 訓練開始前にsplitと入力ハッシュを固定し、全出力一致を確認する。
- A2: 同一プロセス内でsofelとHBまたはFTを交互に計測し、通常版とPGO版の実行順も交替して3回以上測る。
- A3: 各群のCPUサイクル数、命令数、経過時間、0.50以下の件数、最大退行を記録する。
- A4: 通常版とPGO版のCPUプロファイルを同じ入力で採取する。
- A5: 訓練費、merge費、ビルド時間、バイナリサイズ、profile容量を性能結果と分けて報告する。
- A6: 改善と退行を `docs/research/` に追記し、スナップショットを `docs/benchmarks/` に保存する。

## テスト設計

`root_adr0286_i1_output_equivalence` で既存の全glyphと全画素比較を通常版とPGO版へ適用する。
`root_adr0286_i3_i4_split_manifest` で訓練とholdoutの名前、選択行、blobとtextのハッシュ、raw一覧を検査する。
I2はビルドmanifestと実際のコンパイラ起動引数を照合する。
訓練のprofile収集範囲は許可外入力を開かないことをログで確認する。

## トレードオフ

訓練集合はLatinと静的輪郭に偏るため、holdoutのscriptと可変フォントで退行する可能性がある。
未学習入力に対する無偏りを保証せず、固定splitでの汎化結果として報告する。
訓練集合だけの改善を全体の達成としない。
ローカルの一時ツールが失われた場合は、同じ配布物の利用条件を確認してから再実行する。

## 参考文献

- `Cargo.toml` の `rust-version = "1.99"`。
- `git show 675e3109:bench/src/main.rs` の `Bench::wanted`。
- `/private/tmp/sofel-llvm-profdata-path` が指す実行ファイルの `--version` 出力。LLVM 23.1.5-rust-1.100.1-stable。
- Rust 1.100.1の `lib/rustlib/multirust-channel-manifest.toml` 1202行から1207行。配布物とハッシュ確認は指示者の取得記録を保存する。
