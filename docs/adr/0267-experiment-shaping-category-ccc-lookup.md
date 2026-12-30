# ADR 0267: シェーピングでカテゴリと結合クラスを一度に引く試行

Status: discarded

## 文脈

Unicode の四属性を統合する [root ADR 0265](0265-experiment-unified-unicode-properties.md) の試行では、四属性を一緒に読む項目が速くなった一方、結合クラスなどの単独照会に退行があった。
シェーピングの `set_unicode_props` と `set_unicode_props_soa` はカテゴリを取得し、必要な分岐で結合クラスも取得する。
この二つの属性だけを同時に引く専用経路を試す。

## 調査した事項

`675e3109` の `crates/sofel-shape/src/normalize.rs` は `set_unicode_props_soa` と `set_unicode_props` の双方で `general_category` を呼び、非 ASCII の一部で `modified_combining_class` を呼ぶ。
`modified_combining_class` は UCD の結合クラスを一部のコードポイントで付け替えるため、結合クラスの取得経路を変えても付け替え規則を維持する必要がある。
`675e3109` の `sofel-unicode` はカテゴリと結合クラスの単独 API と生成表を別々に持つ。
隔離 PoC で追加したカテゴリと結合クラスの packed table は 28,640 バイトであり、既存の二表の合計 24,373 バイトに上乗せされる。
root [ADR 0265](0265-experiment-unified-unicode-properties.md) の先行試行では、四属性同時の HB 比は 0.546 から 0.232 へ改善した一方、単独照会は CCC が 1.421 倍、Script が 1.115 倍、カテゴリが 1.014 倍だったと報告された。
この数値の生ログはこの ADR の作成時点では未確認であり、今回の採否には同じ条件での再計測を用いる。

## 実装すること

1. `675e3109` の隔離コピーで、カテゴリと結合クラスの組を取得する公開関数を追加する。
2. 既存の四属性の単独 API と生成表は維持し、生成器で同じ UCD 入力からカテゴリと結合クラスの組の表を追加する。
3. `set_unicode_props` と `set_unicode_props_soa` にある該当の取得を組の照会に置き換え、`modified_combining_class` の付け替え規則を保つ。
4. 表の追加バイト数とバイナリサイズの差を測り、重複の費用を記録する。
5. 既存のシェーピングと Unicode のテストを実行し、全コードポイントと範囲外について組の値が単独 API の値と一致することを確かめる。
6. 既存のシェーピングベンチマークの入口で前後を同じ入力から計測し、プロファイル、サイクル数、命令数、経過時間を `docs/research/` に記録する。

## 実装しないこと

四属性をすべて統合する表は移さない。
`modified_combining_class` の付け替え規則と公開されている単独 API の意味は変更しない。

## 不変条件

- I1: すべてのコードポイントで組の第一成分は `general_category`、第二成分は `combining_class` と一致する。
- I2: `set_unicode_props` と `set_unicode_props_soa` の出力は、付け替え規則を含めて旧実装と一致する。
- I3: 四属性の単独 API と生成表の値は旧実装と一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| ASCII の文字 | 組と単独 API の値、シェーピングの属性が一致する | I1, I2, I3 |
| 結合クラスが 0 以外の文字 | 組と単独 API の値が一致する | I1, I2, I3 |
| 結合クラスを付け替える文字 | シェーピングの付け替え後の値が一致する | I1, I2 |
| U+10FFFF と U+110000 | 範囲の終端と範囲外で一致する | I1, I2, I3 |

## 受けいれ条件

- A1: 既存の Unicode とシェーピングのテストが通る。
- A2: 組の全コードポイント対照と、シェーピングの旧実装との出力対照が通る。
- A3: 追加表のバイト数とバイナリサイズ差を記録する。
- A4: シェーピングベンチマークの前後プロファイルと性能値を保存し、単独 API の退行も調べる。

## テスト設計

`adr0267_i1_pair_matches_individual_properties` は U+0000 から U+10FFFF と範囲外を走査し、組と単独 API を比較する。
`adr0267_i2_modified_combining_class_matches_old` は付け替え対象を含む文字列で `set_unicode_props` と `set_unicode_props_soa` の結果を旧版と照合する。
`A3` は生成した表の宣言サイズと、前後の release バイナリのサイズを記録する。
`A4` は既存の bench の同じフィルタで前後を測る。

## トレードオフ

単独 API の表を残すため、組の表はデータを重複させる。
性能改善と追加サイズを併記し、シェーピング全体の改善が追加費用に見合うか評価する。

## 参考文献

- [root ADR 0019](0019-unicode-character-data.md)
- [root ADR 0265](0265-experiment-unified-unicode-properties.md)
- `675e3109` の `crates/sofel-shape/src/normalize.rs`、`crates/sofel-unicode/src/lib.rs`、`tools/gen-unicode/src/main.rs`
