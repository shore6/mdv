# mdv

Markdown を**すばやく、きれいに**表示するビューアです。ターミナルで `mdv README.md` と打つとウィンドウが開き、エディタで保存するたびに表示が更新されます。

## 特長

| 項目 | 内容 |
|:--|:--|
| 起動 | ウィンドウはすぐに表示、ターミナルも即座に戻る |
| テーマ | ライト / ダーク / ブルー / 自動 |
| 書き出し | `mdv-pdf` で PDF・単一 HTML に出力 |

> [!TIP]
> `t` キーでテーマを切り替え、`?` でショートカットの一覧を表示します。

```rust
fn main() {
    let theme = "blue"; // light, dark, blue, auto
    println!("Hello from mdv ({theme})");
}
```

数式も表示できます: $e^{i\pi} + 1 = 0$
