# sofelのシェーピングをInstrumentsと割り当て計測で調べる（2026-12-13）

## 概要

日本語9,999字とReact DOMのコード9,971字のCPUサンプルを取り、文字対応、正規化、lookup適用を分けた。
日本語の1ランでは、文字対応を再生する試作が全6ブロックで短縮し、中央値は1,069.1 µsから367.5 µsに下がった。
Source Serifのスクリプト・言語選択の再計測では、ScriptListを直接読む試作の中央値が31.103 µsから12.698 µsに下がった。

## 測定経路

```mermaid
flowchart LR
    Corpus["固定フォントと入力"] --> Shape["現行版のシェーピング"]
    Corpus --> Isolate["文字対応と選択の単体試作"]
    Shape --> CPU["InstrumentsのCPU標本"]
    Shape --> Wall["sofelの計時と出力照合"]
    Isolate --> ABBA["同じバイナリで交互計時"]
    Mixed["既存のグリフコーパス"] --> Alloc["sofelのRust割り当て計測"]
```

## 環境と方法

基準はmainの `76644e77104728d4eb0b2e7efa4e3ac832fe1409`。
Apple M1 Max、64 GB、macOS 27.0 `26A428`、Instruments 27.2 `27B52` で測った。
固定テキストのハーネスはRust 1.99.1のrelease、`debug=1`。
既存のコーパス用ハーネスはRust 1.100.0のrelease、`debug="line-tables-only"`。
既存ハーネスは `cec71815` の作業ツリーでビルドした。このコミットから基準までに `crates/`、`bench/`、`docs/research/` の差分はない。

固定入力とフォントはHarfBuzz `3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372` にある。
`ja-runs.txt` と `react-dom.txt` を改行を除いた文字数が10,000を超えない最後の行まで取った。
日本語は同じ9,999字の単一ランと4,535ラン、コードは9,971字の214ランを使った。
比較用の `code-long` ではコードを1ランに連結し、`ja-unique` ではU+4E00から始まる9,999個の異なる文字を使った。

| ファイル | SHA-256 |
| --- | --- |
| Mplus1p-Regular.ttf | `ebbb56c23c64e512e2c1e8ccebca40347df7f93195438925e214b026c06b7117` |
| SourceSerifVariable-Roman.ttf | `dc2e1afa4f67546bbd9bc2f6515a00c000042a4b8d99f825a0fcad656ed83170` |
| japanese-long.txt | `1974dab34ee435a1341a1210de8e50cdf4d3a84c8cf71e4ac0eae14f0b840ff6` |
| japanese.txt | `8742aa8f901008fdc01b07f69adcdf6a0f9b1dbc6dee108345d5994839f88827` |
| code.txt | `9d3538d8d74186d03a19c9d268c50425ba1be802127af7d5dc24ad4b5e416be3` |
| code-long.txt | `ec701d2c40a649800e3f22f10db0d690ba4a3177f9d7ad92693c2e13494f2b0d` |
| ja-unique.txt | `bf137cff2d5142b3338f9301e6a2fee49b7d135061ff99b98d3fa88dbce07b00` |

## 結果

### CPUサンプル

Instruments Time Profilerを6秒で起動し、書き出した `time-profile` から `shape_internal` または `shape_with_extents` を持つスタックを数えた。
以下はその標本内の割合である。
複数の関数を含むスタックは複数の列に入る。
`Coverage::get` の列はスタックの先頭だけを数えた。[集計](../research/2026-12-13-sofel-rust-profile/cpu.tsv)

| 対象 | 標本数 | lookup適用 | 正規化 | `nominal_glyph_raw` | `ClassDef::get` | `Coverage::get` が末端 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 日本語の単一ラン | 2,077 | 39.2% | 28.8% | 21.8% | 20.7% | 7.9% |
| 実コード214ラン | 1,551 | 72.3% | 8.4% | 5.6% | 15.2% | 21.0% |

既存のsofelコーパスで、ウォームアップ後に `sofel_shape_unplanned` を1バッチ1万件実行した。
Rust割り当て計測は595,570回、438,831,948バイトの要求を記録した。
`Layout::new` から呼ばれたGSUBとGPOSのサブテーブル用ベクターの確保と伸長の上位4スタックは326,861,920バイトだった。
別に測った自動ヒント2万件では68,396回、55,703,116バイトだった。
バイト数は確保要求の累計である。[割り当ての記録](../research/2026-12-13-sofel-rust-profile/allocations.tsv)

### プロファイラを外した計時

AとBを同じバイナリに置き、ABBAとBAABを交互に6ブロック実行した。
各版の12標本から上側の中央値を取り、必要な箇所では中央値からの絶対偏差にも同じ集計を使った。
文字対応は1標本500回、選択の問い合わせは1標本2,000回。
文字対応の両版の全出力と、問い合わせの2フォント・計40組の選択結果は一致した。[全反復の記録](../research/2026-12-13-sofel-rust-profile/timing.txt)

| 対象 | 1回 | 現行の中央値 | 試作の中央値 | 差 |
| --- | --- | ---: | ---: | ---: |
| 日本語単一ランの文字対応 | 9,999字 | 1,069.1 µs | 367.5 µs | −65.6% |
| 連結した実コードの文字対応 | 9,971字 | 537.4 µs | 36.0 µs | −93.3% |
| 異なる文字の文字対応 | 9,999字 | 907.2 µs | 812.9 µs | −10.4% |
| Source Serifのスクリプト・言語選択、再計測 | 1照会 | 31.103 µs（MAD 6.446 µs） | 12.698 µs（MAD 3.709 µs） | −59.2% |
| Mplus 1pのスクリプト・言語選択、再計測 | 1照会 | 30.087 µs（MAD 8.681 µs） | 29.193 µs（MAD 12.318 µs） | −3.0% |

日本語単一ランの文字対応は、各ブロックのA・B平均を比較して59.2〜72.5%短縮した。
連結コードでは93.0〜97.2%短縮した。
異なる文字ではブロックごとの結果が24.9%短縮から63.2%増加までばらついた。
日本語の4,535短ランと実コード214ランは、すべて閾値の256文字を下回り、試作側も既定の照会関数を呼んだ。
この対照の中央値は日本語で−2.9%、実コードで+17.9%だった。
同じ照会経路の対照でも揺れが見えたため、統合後の短ランへの影響は再度測る。

シェーピング全体は、同じプランを再利用した場合と、ランごとにプランを新規作成した場合を比較した。
入力から出力7フィールドのハッシュを計算するまでの計時で、3入力とも両経路のハッシュは一致した。

| 対象 | プラン再利用、中央値 ± MAD | プラン新規作成、中央値 ± MAD |
| --- | ---: | ---: |
| 日本語の単一ラン | 10.417 ± 4.210 ms | 7.829 ± 2.004 ms |
| 日本語4,535ラン | 9.485 ± 5.599 ms | 299.631 ± 61.308 ms |
| 実コード214ラン | 3.409 ± 0.040 ms | 7.840 ± 0.129 ms |

単一ランのプラン再利用と新規作成の差は揺れと同程度だった。
短いランを連続して処理する2ケースでは、プランを毎回作る費用が明確に表れた。

## 再現

[計測プログラム](../research/2026-12-13-sofel-rust-profile/src/main.rs) の `cmap` は512枠の文字対応試作、`layout` はScriptListの直接参照、`time` はプラン作成有無の区間計時である。
実行すると集計前の各標本も表示する。
以下はリポジトリのルートから実行する。
HarfBuzzの固定コミットを取得したディレクトリが別にあれば、`SOFEL_PROFILE_HARFBUZZ` にそのパスを指定する。

```sh
d=docs/research/2026-12-13-sofel-rust-profile
out="$PWD/target/profile-2026-12-13"
hb="${SOFEL_PROFILE_HARFBUZZ:-$PWD/target/testdata/harfbuzz}"
mkdir -p "$out"
ruby - "$hb/perf/texts" "$out" <<'RUBY'
input, out = ARGV
{'ja-runs.txt' => 'japanese.txt', 'react-dom.txt' => 'code.txt'}.each do |source, name|
  rest = 10_000
  selected = File.foreach(File.join(input, source), encoding: 'UTF-8').take_while do |line|
    (rest -= line.chomp.length) >= 0
  end
  File.write(File.join(out, name), selected.join)
  joined = name == 'japanese.txt' ? 'japanese-long.txt' : 'code-long.txt'
  File.write(File.join(out, joined), selected.map(&:chomp).join)
end
File.write(File.join(out, 'ja-unique.txt'), (0x4e00...(0x4e00 + 9999)).to_a.pack('U*'))
RUBY
cargo +1.99 build --locked --release --manifest-path "$d/Cargo.toml" --target-dir "$out"
bin="$out/release/sofel-profile-probe"
mplus="$hb/test/api/fonts/Mplus1p-Regular.ttf"
serif="$hb/test/subset/data/fonts/SourceSerifVariable-Roman.ttf"
"$bin" cmap "$mplus" "$out/japanese-long.txt" Hani ja single
"$bin" layout "$serif" "$out/code.txt" Latn en lines
"$bin" time "$mplus" "$out/japanese.txt" Hani ja lines
xcrun xctrace record --template 'Time Profiler' --time-limit 6s --no-prompt \
  --output "$out/ja-long.trace" --launch -- \
  "$bin" cpu "$mplus" "$out/japanese-long.txt" Hani ja single 9
xcrun xctrace export --input "$out/ja-long.trace" \
  --xpath '/trace-toc/run[@number="1"]/data/table[@schema="time-profile"]' \
  --output "$out/ja-long.cpu.xml"
```

`code` のCPU記録では、同じ手順でフォントを `$serif`、入力を `$out/code.txt`、言語と分割を `Latn en lines` にする。
元の `.trace` とXMLは作業ツリーの `target/profile-probe/` にある。
コーパスの割り当て計測では [既存のハーネス](../research/2026-12-06-diverse-char-rendering/run-bench.sh) をビルドし、`--rust-alloc sofel_shape_unplanned` または `--rust-alloc sofel_hint_auto` を渡した。
このコーパスはローカルに入っているシステムフォントとテストフォントを含む。

## 限界

文字対応の短縮率は照会単体の値である。
シェーピングにキャッシュを組み込んだ版、Linux、WASIとHarfBuzz・FreeType同時比較の今回の値は未計測である。
macOSの計時の揺れが大きい項目は、縮小したテストとCIの同一ランナーで再計測する。

## 参考文献

- [sofelの正規化](../../crates/sofel-shape/src/normalize.rs)、[テーブル準備](../../crates/sofel-shape/src/layout/mod.rs)、[スクリプトと言語の問い合わせ](../../crates/sofel-shape/src/plan.rs)
- [The Cargo Book, profile settings](https://doc.rust-lang.org/cargo/reference/profiles.html#debug)
- [Apple, Analyzing CPU profiles with call tree views](https://developer.apple.com/documentation/xcode/analyzing-cpu-profiles-with-call-tree-views)
- [HarfBuzzのcmapアクセラレーター、3df40d9](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/hb-ot-cmap-table.hh#L2170-L2335)
