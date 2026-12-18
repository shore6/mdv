---
title: mdv sample
---

# mdv サンプルドキュメント

**mdv** は Markdown を素早く、きれいに表示するためのビューアです。
この段落は日本語の文章が
改行をまたいでも余計な空白が入らないことを確認するためのものです。
English text on the next line keeps its space.

## 各種命令詳細

### データ転送系

| ニーモニック | 命令コード(1st byte) | (2nd byte) | フラグ変化 | 動作記述 |
|:---:|:---:|:---:|:---:|:---:|
| MOV sreg, dreg | 0000ssdd | - | - | dreg <- sreg |
| LD adrs8, dreg | 100000dd | adrs8 | - | dreg <- MEM[adrs8] |
| ST sreg, adrs8 | 1010ss00 | adrs8 | - | MEM[adrs8] <- sreg |

### 演算系(2オペランド)

| ニーモニック | 命令コード(1st byte) | (2nd byte) | フラグ変化 | 動作記述 |
|:---:|:---:|:---:|:---:|:---:|
| ADD reg | 001000rr | - | @ | Areg <- Areg + reg |
| SUB reg | 001010rr | - | @ | Areg <- Areg + !reg + 1 |
| EOR reg | 001111rr | - | @ | Areg <- Areg ^ reg |

- `!reg` は reg の否定を示す
- フラグ変化の `@` は、すべてのフラグが影響を受けうることを示す
  - ネストしたリスト
    1. 番号付き
    2. リスト

## Inline formatting

Text with **bold**, *italic*, ~~strikethrough~~, `inline code`, <kbd>Ctrl</kbd> + <kbd>C</kbd>,
a [link](https://example.com), an autolink https://www.rust-lang.org and an emoji :rocket:.
**「重要」**です。H<sub>2</sub>O and x<sup>2</sup>. <mark>Highlighted</mark> text.

> A blockquote with *emphasis* and `code`.
>
> > Nested quote.

> [!NOTE]
> 補足情報です。Useful information that users should know.

> [!TIP]
> Helpful advice for doing things better.

> [!IMPORTANT]
> Key information users need to know.

> [!WARNING]
> Urgent info that needs immediate attention.

> [!CAUTION]
> Advises about risks or negative outcomes.

## Code

```rust
use std::collections::HashMap;

/// Count words in a text.
fn count(text: &str) -> HashMap<&str, usize> {
    let mut map = HashMap::new();
    for w in text.split_whitespace() {
        *map.entry(w).or_insert(0) += 1; // 数える
    }
    map
}
```

```verilog
module counter #(parameter WIDTH = 8) (
    input  wire             clk,
    input  wire             rst_n,
    output reg [WIDTH-1:0]  q
);
    always @(posedge clk or negedge rst_n)
        if (!rst_n) q <= 0;
        else        q <= q + 1'b1;
endmodule
```

```python
def fib(n: int) -> int:
    """Return the n-th Fibonacci number."""
    a, b = 0, 1
    for _ in range(n):
        a, b = b, a + b
    return a
```

```diff
- old line
+ new line
```

```
plain code block without a language — a very long line that should scroll horizontally instead of wrapping inside the code block area.
```

## Math

Euler: $e^{i\pi} + 1 = 0$, and the Gaussian integral:

$$
\int_{-\infty}^{\infty} e^{-x^2}\,dx = \sqrt{\pi}
$$

## Task list

- [x] Render Markdown
- [x] Highlight code
- [ ] Take over the world

## HTML

<details>
<summary>Click to expand</summary>

Hidden content with **Markdown** inside.

</details>

<div align="center">
  <img src="logo.svg" width="96" alt="logo">
  <p><b>Centered</b> HTML block</p>
</div>

## Footnotes

Here is a footnote reference[^1] and another[^note].

[^1]: The first footnote.
[^note]: 脚注も日本語で書けます。

---

Last paragraph.
