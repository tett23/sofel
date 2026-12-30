# ADR 0364: 結合経路の cold で AAT と cmap の検証短縮を組み合わせる

Status: proposed

## 文脈

[root ADR 0351](0351-experiment-cold-integrated-profile.md) の 1,000 字の cold プロファイルでは、cmap の group 検証と AAT の状態表の読取りが上位にある。[root ADR 0353](0353-experiment-aat-extended-state-row-admission.md) の AAT の定幅行と [root ADR 0359](0359-experiment-cmap-group-record-scan.md) の cmap の group 列は、別々のフォント検証を短縮した。両方を適用した場合の出力と費用を調べる。

## 決定

[root ADR 0351](0351-experiment-cold-integrated-profile.md) の固定ソースに、[root ADR 0353](0353-experiment-aat-extended-state-row-admission.md) の AAT 拡張状態表と [root ADR 0359](0359-experiment-cmap-group-record-scan.md) の cmap 検証の差分を合わせる。入力と検証順、既存のエラー、glyph・位置・寸法・画素を各差分の照合条件に揃える。最初の face 構築でグループを検証し、各ラウンドでは新規の face、plan、描画作業領域を使う。

## 受けいれ条件

- 対照と試行で 100・1,000・10,000 字の 5/40/440 行を HB+FT と照合し、描画出力と計時入力の一致を確認する。
- 同じ release profile で 3 組、各 12 cold ラウンドを交互に計り、1,000 字の双方の CPU プロファイルを採る。処理全体、各検証のプロファイル、単独の試行との比較を記録する。
