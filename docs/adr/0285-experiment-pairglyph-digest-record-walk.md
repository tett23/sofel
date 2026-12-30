# ADR 0285: PairGlyphs の second digest を連続レコード走査で計算する試行

Status: discarded

## 文脈

文字列workspace再利用後に残ったGPOS digest構築を、既存のlazy cache寿命を維持したまま短縮する試行を行う。
`string-workspace-sofel_reuse-profile.txt` の534行では `compute_pos_digest_second` がトップスタック181標本、24行の総数は2420標本だった。
全除去してもこの採取範囲の短縮上限は7.48%、半減なら3.74%である。
この試行は全体最適化の一部として評価する。

## 調査した事項

digestは同じテーブルで毎回無条件に作り直されるわけではない。
`ensure_buffer_lazy_cache` はbufferのcacheを再利用し、`sync_tables` がGSUBまたは既に同期済みのGPOSのキー変更時にテーブルcacheをリセットする。
実装は `layout/apply.rs` の4725行と `buffer.rs` の1405行以降にある。
一つのworkspaceで異なるフォントのrunを処理するとこの条件に該当し、ShapePlanの再利用だけではbuffer内のdigestを保持できない。
今回の採取で何回がテーブル切替による再構築だったかは未計測である。

PairGlyphsのdigestは各PairSetの全second glyphを読み、Digestへ追加する。
`layout/mod.rs` の811行以降と `sofel-read/src/gpos.rs` の441行で確認した。
現在は各レコードでstrideを求め、添字からレコードの範囲を取得する。
GPOSの他形式にも同じ関数を使うため、181標本全部をPairGlyphsだけの費用とは断定できない。

## 実装すること

検証済みPairSetのレコード列を一定strideで順に読み、second glyphだけを返す走査を追加する。
strideとglyph幅は走査開始時に一度計算し、次のレコードへ進むたびに添字から範囲を作り直す処理を減らす。
既存 `second_glyph` と既存公開APIは維持し、必要な安全な走査APIを追加する。
新しい走査を `compute_pos_digest_second` のPairGlyphs分岐だけで使う。

最初に診断ビルドでGPOS形式別の構築回数、PairSet数、訪問レコード数、digestがfullになった位置、テーブル切替回数を記録する。
時間計測ビルドではカウンターを除去する。
計算結果と走査順序を対照と揃え、既存のfull到達時の早期終了を維持する。

## 実装しないこと

cacheの所有者、テーブルキー、無効化条件、lazy構築の開始条件、ShapePlanの公開APIを変更しない。
複数フォントのdigest保持、全GPOSの事前構築、digestを常にfullにする近似は行わない。
PairClassesとcontext形式の計算は本試行の対象外とする。

## 型とアルゴリズム

走査状態は検証済みの借用レコードスライス、glyph幅、stride、残りレコード数とする。
追加のヒープ領域は持たず、各レコードの先頭から既存と同じ16bitまたは24bitのglyph IDを読む。
レコード境界の取得には安全なslice操作を用いる。
元の `PairSets::get` が失敗または欠落を返す場合と、second glyphを取得できない場合は従来どおり `Digest::full()` を返す。

## 不変条件

- I1: 各PairSetの全second glyphと最終Digestは既存の添字走査と一致する。
- I2: 不正入力の拒否または保守的なfullへのフォールバックと早期終了条件が一致する。
- I3: 全glyph ID、cluster、advance、offset、flags、成功または失敗、`max_ops` の消費が対照と一致する。
- I4: cacheの無効化と保持容量は対照と同じで、新規ヒープ確保を追加しない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空、1レコード、多数レコード | 同じsecond glyph列とDigestになる | I1 |
| value formatとglyph幅の各組み合わせ | 同じstrideと読み取りになる | I1, I2 |
| 切れた末尾、不正offset、欠落PairSet | 同じ拒否またはfullになる | I2 |
| 早期full、重複glyph、未整列glyph | 元の訪問順とDigestになる | I1, I2 |
| 同じフォントの反復とA→B→Aの切替 | 同じcache寿命とshape結果になる | I3, I4 |

## 受けいれ条件

- A1: 境界入力と既存GPOSテストでI1からI4を満たす。
- A2: strict 100字の全行画像と全位置が対照と一致する。
- A3: 同一プロセスでHB+FTとsofelを交互に測り、対照と試行のサイクル数、命令数、プロファイルを3回以上記録する。
- A4: cold、同一フォントwarm、複数フォントworkspaceの各条件で効果と退行を分ける。
- A5: 形式別診断と成功または失敗を `docs/research/` に追記し、測定を `docs/benchmarks/` に保存する。

## テスト設計

`root_adr0285_i1_i2_second_glyph_walk` で既存の添字走査と新しい走査を全要素比較する。
`root_adr0285_i3_shape_equivalence` で固定入力の全出力と操作数を照合する。
`root_adr0285_i4_font_switch` で同一フォント反復とA→B→A切替のcache挙動を検査する。
性能計測は現在のworkspace再利用版を固定対照とし、同じ入力、フォント、ppem、参照メトリクス経路を維持する。

## トレードオフ

添字計算が既に最適化されている場合は改善せず、iterator抽象化によって退行する可能性もある。
PairGlyphsの比率は未測定であり、7.48%は本変更で期待する削減量ではない。
cacheを跨いで保持する案は無効化とメモリ契約の変更を伴うため、この独立試行の結果を得てから検討する。
恒久的な性能予算は変更しない。

## 参考文献

- `docs/research/2026-12-30-hb-ft-2x/raw/string-workspace-sofel_reuse-profile.txt` 24行と534行。
- `crates/sofel-shape/src/layout/apply.rs` 1244行と4725行。
- `crates/sofel-shape/src/buffer.rs` 1405行から1435行。
- `crates/sofel-shape/src/layout/mod.rs` 811行から835行。
- `crates/sofel-read/src/gpos.rs` 363行から445行。
