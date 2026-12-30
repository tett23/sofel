# ADR 0343: 公開済み TrueType 関数の番号引きを密度に応じて選ぶ

Status: discarded

## 文脈

[root ADR 0320](0320-experiment-native-hint-empty-glyph-zone.md) の固定版では、公開済み FDEF/IDEF の本体を `Arc<BTreeMap<K, Box<[u8]>>>` で共有し、CALL、LOOPCALL と IDEF の番号を木から探す。[root ADR 0323](0323-experiment-truetype-published-call-frames.md) は公開関数の frame だけを単独で試し、warm と cold face のサイクル数が改善しなかった。先行 `9a0ecdbc` の別の要素である番号引きだけを切り出し、同じ固定版と比較する。

## 調査した事項

現行の `Definitions::publish_from` は準備済みの本体を `Arc` に置き、glyph 内の局所再定義は `State` の `BTreeMap` に残す。`def_body` は局所の本体を先に探し、再定義中でも使えるよう `Cow::Owned` にコピーする。公開済み本体は借用し、`def_contains` と `def_len` は IDEF の定義数制限に使う。先行の `SharedBodies` は最大番号+1個の `places` を作るため、定義が少なく番号だけ大きい場合に cold の確保量が増える。

## 実装すること

[root ADR 0320](0320-experiment-native-hint-empty-glyph-zone.md) の測定済み版を対照とし、`crates/sofel-outline/src/tt_hint.rs` の公開済み本体の保持と検索だけを変更する。`Arc<SharedBodies<K>>` を `Definitions` が共有し、`SharedBodies` は小さく密な番号範囲では番号→本体位置の配列を使う。疎な大番号では既存の `BTreeMap` を保持し、最大番号だけで比例する配列を確保しない。密な条件は最大番号+1が定義数の8倍以下、かつ4,096以下とする。IDEF の番号は既存どおり `u8` に限定する。

公開後の `def_body`、`def_contains`、`def_len` は局所本体を先に扱い、公開済み本体の借用と定義数を既存どおり返す。`publish_from` は `Arc` が一意なら本体を移し、共有済みなら本体を複製してから新定義を統合する。番号引き以外の opcode parser、CALL/LOOPCALL/IDEF の実行、命令予算、呼出し深さ、エラーの順序は変えない。固定5フォントで実際に公開された FDEF/IDEF 番号の最小・最大・定義数と密/疎の選択を取得できれば、計時外の診断として保存する。

## 実装しないこと

先行 `9a0ecdbc` の CALL frame、命令 parser、opcode handler、追加の配列展開、native hint の点座標と丸めは変更しない。公開 iterator、Scratch と Font の API、FreeType 参照の測定入口は変えない。

## 型とデータ構造

`SharedBodies<K>` は `Indexed { bodies: Vec<(K, Box<[u8]>)>, places: Vec<u32> }` と `Sparse(Bodies<K>)` を持つ。`places[id]` は0を未定義、1以上を `bodies` の位置+1とする。密な場合の番号表は最大4,096要素、かつ定義数の8倍までに制限する。疎な場合は従来の `BTreeMap` だけを保持する。

## 不変条件

- I1: 同じ公開定義と局所再定義について、`def_body`、`def_contains`、`def_len` の値と優先順位は対照と一致する。
- I2: `Arc` 共有後の publish と局所再定義では既存の copy-on-write と借用の境界を維持し、呼出し中の本体の値は変わらない。
- I3: CALL/LOOPCALL/IDEF の命令予算、深さ、エラーの順序、最終点座標、生タグ、輪郭終点、advance は対照と一致する。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空、番号0、連続した複数番号 | 定義数と密な番号引きが一致 | I1 |
| 少数の番号4,095・65,535、疎なIDEF番号 | 配列の上限を超えず、検索結果が一致 | I1, I2 |
| clone後のpublish、局所再定義と再帰呼出し | 公開側と局所側の本体・優先順位が一致 | I1, I2, I3 |
| 不明ID、IDEF数制限、深さと予算の境界 | 同じエラーと実行結果 | I1, I3 |

## 受けいれ条件

A1 は密・疎・空・最大番号の合成テストと既存のTrueType nativeテストを通す。A2 は計時前にFreeType v40と固定5フォント全15,498件、fresh faceのcold30組を対照と試行で全フィールド照合する。A3 は同じ25項目の3組交互でwarm、cold face、first loadのns/cycles/instructionsと最大RSSを記録する。A4 はRobotoとComfortaaのwarm Normalを両版各4秒標準QoS CPU sampleし、番号引きとCALLの経路を確認する。採用・不採用と失敗をresearchに残す。

## テスト設計

`root_adr0343_i1_i2_*` は密な連番、疎な大番号、未定義、局所優先、clone後の再publishを従来のBTreeMapと比較する。`root_adr0343_i3_*` は既存の呼出し・IDEF・予算テストを使う。対照と試行の共通benchmark 5ファイルとFT/HB/shim静的ライブラリのSHA-256を照合し、全glyphの完全照合とcoldの新規face照合を先に済ませてから性能を測る。

## トレードオフ

密な番号表は検索時の木走査を減らす一方、publish時に番号表を作り、coldの確保と初期化を増やす。疎な番号では既存の木へ戻すため、速度が改善しない場合がある。番号表の閾値はこの独立試行の固定条件であり、性能結果が出る前に変更しない。

## 参考文献

- [root ADR 0320](0320-experiment-native-hint-empty-glyph-zone.md)、[root ADR 0323](0323-experiment-truetype-published-call-frames.md)。固定対照と別要素の結果。
- `9a0ecdbc:crates/sofel-outline/src/tt_hint.rs:22–127`。先行の `SharedBodies` 混合実装。
- `crates/sofel-outline/src/tt_hint.rs:17–89, 2037–2084, 2240–2250`。現在の公開・局所定義と呼出し。
