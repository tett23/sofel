# 実コードの GPOS PairPos で Coverage と ClassDef を引く費用

Source SerifでReact DOMを整形した以前のCPUプロファイルでは、シェーピングの1,551標本のうち72.3%がlookupの適用を含んでいた。
`Coverage::get` が末端の標本は21.0%で、`ClassDef::get` は15.2%の標本に含まれていた。
各標本がどのサブテーブルを処理していたかは、その集計からは分からない。[CPUプロファイル](../benchmarks/2026-12-13-sofel-rust-profiling.md)

## 索引の対象

PairPosの形式2は、最初のグリフがCoverageに含まれるかを検査する。
次に二つのグリフのClassDefを引き、クラスの組を使って位置補正レコードを読む。
Coverageを使うのは所属の確認だけなので、この形式に限ればCoverageのインデックスを保持せずに所属をビットで表せる。
ClassDefは範囲を外れたグリフをクラス0として扱う。[OpenTypeのPair Adjustment Positioning](https://learn.microsoft.com/en-us/typography/opentype/spec/gpos#lookup-type-2-subtable-pair-adjustment-positioning) [Class Definition table](https://learn.microsoft.com/en-us/typography/opentype/spec/chapter2#class-definition-table)

sofelの基準 `413da045` では、Coverageのグリフ配列と範囲のどちらも二分探索する。
ClassDefは形式1のクラス配列を直接読み、形式2の範囲を二分探索する。
[HarfBuzzの固定版](https://github.com/harfbuzz/harfbuzz/blob/3df40d9b98d6b32f0e4288d4ecfbb158ddb3a372/src/OT/Layout/GPOS/PairPosFormat2.hh#L214-L256) は、Coverageと二つのClassDefに個別の照会キャッシュを渡す。
sofelには連鎖コンテキストで使うClassDefのキャッシュがある。[ADR 0120](../adr/0120-cache-chaining-context-classdefs.md)

## 固定フォントの構造

固定版HarfBuzzのベンチマーク用フォントから、GPOSのFeatureListで `kern` を選び、参照するlookupの各PairPos形式2を確認した。
SourceSerifVariable-Romanの `kern` はlookup 7で、サブテーブル1〜4にクラス別のペア調整がある。
Mplus1p-Regularの `kern` はlookup 0で、いずれのlookupにもPairPos形式2がなかった。

| Source Serifのサブテーブル | Coverageの形式、レコード数、GID範囲 | ClassDef1の形式、レコード数、GID範囲 | ClassDef2の形式、レコード数、GID範囲 |
| --- | --- | --- | --- |
| lookup 7、1 | 2、117、2〜1,428 | 2、235、2〜1,428 | 1、1,430、1〜1,430 |
| lookup 7、2 | 1、205、11〜1,430 | 2、158、11〜1,430 | 1、1,430、1〜1,430 |
| lookup 7、3 | 1、76、3〜1,422 | 2、68、3〜1,422 | 1、1,430、1〜1,430 |
| lookup 7、4 | 1、57、1〜1,419 | 2、56、1〜1,419 | 1、1,430、1〜1,430 |

## 試したデータ構造

- Coverageは先頭GIDと、その範囲内でCoveredのビットだけが立った64ビット語の配列にする。
- ClassDefは先頭GIDと、範囲内のグリフのクラスを保持した16ビット値の配列にする。穴は0を保持する。
- 形式1と2の順序が正しい表だけを対象にする。GIDの幅が4,096を超える表、順序が壊れた表、重なりのある範囲は既存の照会へ戻す。64 KiBの予算で1プランが保持する索引を制限する。
- 準備費用を比較するため、両方の索引を使う試作に加えて、選択済みのトップレベルGPOS lookupと範囲形式のClassDefにだけ索引を作る試作も用意した。

## 計測から選んだ案

実コード214ランではCoverage単独の短縮がClassDef単独より大きかった。
両方を組み合わせて準備範囲を絞ると、実コードの短縮を保ちながら、Source Serifのプラン生成に上乗せされる時間を小さくできた。
この案はプランを再利用する用途を対象に、[ADR 0210](../adr/0210-index-gpos-pair-coverage-and-classes.md) にまとめた。[前後計測](../benchmarks/2026-12-13-gpos-pair-indexes-native-wasi.md)
