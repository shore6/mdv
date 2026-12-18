//! Building a Windows command line that the child process parses back into
//! exactly the arguments we meant (the rules of `CommandLineToArgvW` and the
//! MSVC runtime, which Rust's `std::env::args` follows).

const BACKSLASH: u16 = b'\\' as u16;
const QUOTE: u16 = b'"' as u16;

/// Append one argument (UTF-16) to `cmd`, separated by a space and quoted if needed.
pub fn push_arg(cmd: &mut Vec<u16>, arg: &[u16]) {
    if !cmd.is_empty() {
        cmd.push(b' ' as u16);
    }
    let needs_quotes = arg.is_empty()
        || arg
            .iter()
            .any(|&c| c == b' ' as u16 || c == b'\t' as u16 || c == b'\n' as u16 || c == 0x0b || c == QUOTE);
    if !needs_quotes {
        cmd.extend_from_slice(arg);
        return;
    }
    cmd.push(QUOTE);
    let mut backslashes = 0usize;
    for &c in arg {
        if c == BACKSLASH {
            backslashes += 1;
            continue;
        }
        // Backslashes are only special in front of a quote.
        let n = if c == QUOTE { backslashes * 2 + 1 } else { backslashes };
        cmd.extend(std::iter::repeat_n(BACKSLASH, n));
        backslashes = 0;
        cmd.push(c);
    }
    // Before the closing quote they all need escaping.
    cmd.extend(std::iter::repeat_n(BACKSLASH, backslashes * 2));
    cmd.push(QUOTE);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reference parser for arguments after the program name (MSVC rules).
    fn parse(cmd: &str) -> Vec<String> {
        let chars: Vec<char> = cmd.chars().collect();
        let mut args = Vec::new();
        let mut i = 0;
        loop {
            while i < chars.len() && (chars[i] == ' ' || chars[i] == '\t') {
                i += 1;
            }
            if i >= chars.len() {
                return args;
            }
            let mut arg = String::new();
            let mut quoted = false;
            while i < chars.len() {
                let c = chars[i];
                if c == '\\' {
                    let start = i;
                    while i < chars.len() && chars[i] == '\\' {
                        i += 1;
                    }
                    let n = i - start;
                    if i < chars.len() && chars[i] == '"' {
                        arg.extend(std::iter::repeat_n('\\', n / 2));
                        if n % 2 == 1 {
                            arg.push('"');
                            i += 1;
                        }
                    } else {
                        arg.extend(std::iter::repeat_n('\\', n));
                    }
                    continue;
                }
                if c == '"' {
                    if quoted && i + 1 < chars.len() && chars[i + 1] == '"' {
                        arg.push('"');
                        i += 2;
                        continue;
                    }
                    quoted = !quoted;
                    i += 1;
                    continue;
                }
                if !quoted && (c == ' ' || c == '\t') {
                    break;
                }
                arg.push(c);
                i += 1;
            }
            args.push(arg);
        }
    }

    #[test]
    fn round_trips() {
        let cases = [
            "plain",
            "",
            "with space",
            r"C:\Program Files\mdv\",
            r#"say "hi""#,
            r"trailing\\",
            r#"a\"b"#,
            "タブ\tと 日本語",
            r"\\server\share\x.md",
        ];
        let mut cmd = Vec::new();
        for c in &cases {
            push_arg(&mut cmd, &c.encode_utf16().collect::<Vec<_>>());
        }
        let line = String::from_utf16(&cmd).unwrap();
        assert_eq!(
            parse(&line),
            cases.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            "{line}"
        );
    }
}
