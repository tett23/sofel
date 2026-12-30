# Native geometry の保持枠と総容量上限の試行

[root ADR 0362](../../adr/0362-experiment-native-geometry-admission-budget.md) を proposed で起案した。[root ADR 0354](../../adr/0354-experiment-native-prepared-simple-geometry.md) の隔離版から、[差分](native-geometry-budget-trial.patch)の`tt_prepared.rs`だけを変更した。1024→4096のdirect slot拡張と、個別約4KiBを維持したまま固定slot＋admitted値の総要求byte数を4MiB以下へ制限する`AtomicUsize`を追加した。geometryの追加確保後にCASで予算予約し、同一slotへの並行publishで負けた場合はRAII guardが予約を返す。元の公開API・`load_simple`・VM経路と出力条件は変えていない。`patch -p1 --dry-run`は0354の対象1ファイルで成功した。

`SOFEL_REQUIRE_TESTDATA=1 cargo test --offline -j2 -p sofel-outline --lib adr0362 -- --nocapture`は予算枯渇/fallbackと8スレッドの同時publishの2/2 passed。`--lib adr0354`は3/3 passedで、固定5フォントの非計時2巡目cacheキーはRoboto 1915/3359、Comfortaa 0/879、NotoNastaliqUrdu 747/1133、RobotoFlex 421/947、SourceSerifVariable 586/1431だった。要求byte数は順に718,029/0/437,363/179,664/342,680Bで、上限を超えなかった。既存outlineの`--test tt_hint --test tt_limits --test adr0250_allocation -j2`は1+12+1 passed。[短いテスト](raw/native-geometry-budget-short-tests.log)、[5フォント診断](raw/native-geometry-budget-cache-diagnostic.log)、[既存検査](raw/native-geometry-budget-outline-tests.log)。

独立SFNT分類を`python3 docs/research/2026-12-30-hb-ft-2x/native-geometry-budget-admission.py`で実行した。Robotoの0354での衝突907は0になり、eligible1915件全てを保持した。Notoの4KiB拒否4件はそのまま、ほかのフォントも衝突・総予算拒否は0件だった。分類したadmittedとbyte数は上の非計時実cache診断と一致した（Comfortaaはcache自体を作らず0B）。[分類スクリプト](native-geometry-budget-admission.py)と[出力](raw/native-geometry-budget-admission.txt)。productionのhit分岐を直接計数するdiagnosticはまだない。

releaseの15,498件/cold30、warm/cold/first loadの計時とCPU profileは未実施である。
