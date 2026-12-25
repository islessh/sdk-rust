use std::borrow::Cow;

use crate::error::{Error, Result};

/// Unquoted, the shell reads these as syntax.
const RESERVED: [&str; 17] = [
    "case", "coproc", "do", "done", "elif", "else", "esac", "fi", "for", "function", "if", "in", "select", "then",
    "time", "until", "while",
];

/// Shell text inserted into a script without quoting. Create it with [`raw`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raw(String);

/// Mark trusted shell text, such as a glob or a pipe, to go into [`sh!`](crate::sh!) without quoting.
///
/// Never pass it untrusted input.
///
/// ```
/// # use isles::{raw, sh};
/// assert_eq!(sh!("ls {}", raw("*.log")).text().unwrap(), "ls *.log");
/// ```
pub fn raw(text: impl Into<String>) -> Raw {
    Raw(text.into())
}

/// A value for a `{}` in [`sh!`](crate::sh!): text, a number, [`raw`] shell text, or a list of them.
pub trait ShellArg {
    #[doc(hidden)]
    fn shell_word(&self) -> Word<'_>;
}

#[doc(hidden)]
#[derive(Debug)]
pub enum Word<'a> {
    Text(Cow<'a, str>),
    Raw(&'a str),
    List(Vec<Word<'a>>),
}

impl ShellArg for str {
    fn shell_word(&self) -> Word<'_> {
        Word::Text(self.into())
    }
}

impl ShellArg for String {
    fn shell_word(&self) -> Word<'_> {
        self.as_str().shell_word()
    }
}

impl ShellArg for Cow<'_, str> {
    fn shell_word(&self) -> Word<'_> {
        self.as_ref().shell_word()
    }
}

impl ShellArg for Raw {
    fn shell_word(&self) -> Word<'_> {
        Word::Raw(&self.0)
    }
}

impl<T: ShellArg + ?Sized> ShellArg for &T {
    fn shell_word(&self) -> Word<'_> {
        (**self).shell_word()
    }
}

impl<T: ShellArg> ShellArg for [T] {
    fn shell_word(&self) -> Word<'_> {
        Word::List(self.iter().map(ShellArg::shell_word).collect())
    }
}

impl<T: ShellArg, const N: usize> ShellArg for [T; N] {
    fn shell_word(&self) -> Word<'_> {
        self.as_slice().shell_word()
    }
}

impl<T: ShellArg> ShellArg for Vec<T> {
    fn shell_word(&self) -> Word<'_> {
        self.as_slice().shell_word()
    }
}

macro_rules! displayed {
    ($($kind:ty)*) => {$(
        impl ShellArg for $kind {
            fn shell_word(&self) -> Word<'_> {
                Word::Text(self.to_string().into())
            }
        }
    )*};
}
displayed!(bool char f32 f64 i8 i16 i32 i64 i128 isize u8 u16 u32 u64 u128 usize);

/// A shell script for [`Sandbox::exec`](crate::Sandbox::exec): one built by [`sh!`](crate::sh!), or text used as is,
/// from `Script::from`.
#[derive(Debug, Clone)]
pub struct Script(Result<String>);

impl Script {
    /// The script, or why a value could not go into it safely.
    pub fn text(&self) -> Result<&str> {
        self.0.as_deref().map_err(Clone::clone)
    }

    pub(crate) fn into_text(self) -> Result<String> {
        self.0
    }

    #[doc(hidden)]
    pub fn __template(template: &str, args: &[&dyn ShellArg]) -> Self {
        Self(script(&pieces(template), args))
    }
}

impl From<&str> for Script {
    fn from(text: &str) -> Self {
        Self(Ok(text.into()))
    }
}

impl From<String> for Script {
    fn from(text: String) -> Self {
        Self(Ok(text))
    }
}

impl From<&String> for Script {
    fn from(text: &String) -> Self {
        text.as_str().into()
    }
}

/// Build a shell script in which the shell reads each value as text, never as syntax.
///
/// Each `{}` takes the next value. Write `{{` and `}}` for the shell's own braces. The number of values is
/// checked at compile time.
///
/// A value outside quotes becomes one quoted word, and a list one word per item. A value inside quotes is
/// escaped for them. A [`raw`] value goes in as it is. Where no escaping is safe, running the script fails with
/// the code `invalid`: after a backslash or `$`, inside backticks, a comment, `${...}`, arithmetic or an array
/// subscript, and after a here-document.
///
/// ```
/// use isles::sh;
///
/// let message = "fix: handle empty input; rm -rf /";
/// assert_eq!(
///     sh!("git commit -m {}", message).text().unwrap(),
///     "git commit -m 'fix: handle empty input; rm -rf /'"
/// );
/// assert_eq!(sh!("rm {} && echo ${{HOME}}", ["a b", "c"]).text().unwrap(), "rm 'a b' c && echo ${HOME}");
/// ```
///
/// ```compile_fail
/// isles::sh!("echo {} {}", "one");
/// ```
#[macro_export]
macro_rules! sh {
    ($template:literal $(, $value:expr)* $(,)?) => {{
        const _: () = $crate::__check_template($template, <[&str]>::len(&[$(stringify!($value)),*]));
        $crate::Script::__template($template, &[$(&$value),*])
    }};
}

#[doc(hidden)]
pub const fn check_template(template: &str, values: usize) {
    let bytes = template.as_bytes();
    let (mut at, mut found) = (0, 0);
    while at < bytes.len() {
        let next = if at + 1 < bytes.len() { bytes[at + 1] } else { 0 };
        match (bytes[at], next) {
            (b'{', b'{') | (b'}', b'}') => at += 1,
            (b'{', b'}') => {
                found += 1;
                at += 1;
            }
            (b'{' | b'}', _) => {
                panic!("sh! takes only {{}} for a value: write {{{{ and }}}} for the shell's own braces")
            }
            _ => {}
        }
        at += 1;
    }
    assert!(found == values, "sh! needs one value for each {{}}");
}

/// Split a checked template into the text around its placeholders.
fn pieces(template: &str) -> Vec<String> {
    let mut pieces = vec![String::new()];
    let mut chars = template.chars();
    while let Some(char) = chars.next() {
        let next = matches!(char, '{' | '}').then(|| chars.next()).flatten();
        if (char, next) == ('{', Some('}')) {
            pieces.push(String::new());
        } else if let Some(piece) = pieces.last_mut() {
            piece.push(char);
        }
    }
    pieces
}

fn invalid(message: impl Into<String>) -> Error {
    Error::new("invalid", message)
}

fn checked(text: &str) -> Result<&str> {
    if text.contains('\0') {
        return Err(invalid("a shell word cannot contain a NUL character"));
    }
    Ok(text)
}

fn in_quotes(text: &str) -> String {
    // A quote is written '"'"' and not '\'': bash misreads the backslash in an array inside $(...).
    text.replace('\'', r#"'"'"'"#)
}

fn quoted(text: &str) -> String {
    format!("'{}'", in_quotes(text))
}

fn is_plain(text: &str) -> bool {
    let plain = |char: char| char.is_ascii_alphanumeric() || "_/:.@%+-".contains(char);
    // [[ reads an unquoted -n as an operator.
    !text.is_empty() && !text.starts_with('-') && text.chars().all(plain) && !RESERVED.contains(&text)
}

/// Quote one value so a POSIX shell reads it back as exactly one word.
///
/// Fails with the code `invalid` if the value contains a NUL character.
///
/// ```
/// assert_eq!(isles::quote("a b").unwrap(), "'a b'");
/// ```
pub fn quote(value: impl AsRef<str>) -> Result<String> {
    let text = checked(value.as_ref())?;
    Ok(if is_plain(text) { text.into() } else { quoted(text) })
}

fn is_name(char: char) -> bool {
    char.is_ascii_alphanumeric() || char == '_'
}

/// The quoting at one level of a script.
#[derive(Clone, Copy, PartialEq)]
enum Quote {
    None,
    Single,
    Double,
    Comment,
}

/// Where a construct opened: the level, and that level's count of open parentheses.
type Opened = (usize, isize);

/// Follows the quoting of a shell script as it is built, to tell how a value must be escaped where it lands.
///
/// It follows quotes, backslashes, comments, command substitutions and arithmetic. After anything it cannot
/// follow, such as a here-document, it refuses every value: a wrong guess would let one run as code.
struct Scanner {
    /// A `$(` in double quotes opens a level with its own quoting and count of open parentheses.
    levels: Vec<(Quote, isize)>,
    /// The last four characters, with x in place of an escaped one.
    seen: [Option<char>; 4],
    escaped: bool,
    /// `seen`, `named` and `tilde` before the last backslash. The shell removes a backslash and the newline after
    /// it before it reads the text around them.
    before: ([Option<char>; 4], bool, bool),
    backticks: bool,
    /// Open `${` in double quotes.
    braces: usize,
    /// Open `${` outside quotes.
    expansions: usize,
    /// Open `[` after a name: an array subscript, which the shell evaluates as arithmetic.
    subscripts: usize,
    /// Inside `(( ... ))`. It ends when the level or its count of parentheses falls back to these.
    arithmetic: Option<Opened>,
    /// Inside `=( ... )`, an array. bash skips to the next line at an operator in one, even if that line is
    /// inside a quoted value, and inside `$(...)` it reads a backslash in one as text.
    array: Option<Opened>,
    /// The text ends in a variable's name, as in `$HOME`, which a value must not continue.
    named: bool,
    /// The text ends in a `~` prefix, as in `~user`, which a value must not continue.
    tilde: bool,
    lost: Option<&'static str>,
}

impl Scanner {
    fn new() -> Self {
        Self {
            levels: vec![(Quote::None, 0)],
            seen: [None; 4],
            escaped: false,
            before: ([None; 4], false, false),
            backticks: false,
            braces: 0,
            expansions: 0,
            subscripts: 0,
            arithmetic: None,
            array: None,
            named: false,
            tilde: false,
            lost: None,
        }
    }

    fn level(&mut self) -> &mut (Quote, isize) {
        self.levels.last_mut().expect("the first level never closes")
    }

    fn feed(&mut self, text: &str) {
        for char in text.chars() {
            self.step(char);
        }
    }

    fn step(&mut self, char: char) {
        if self.escaped && char == '\n' {
            self.escaped = false;
            (self.seen, self.named, self.tilde) = self.before;
            return;
        }
        let before = (self.seen, self.named, self.tilde);
        let (quote, depth) = *self.level();
        let last = self.seen[3];
        let after = |set: &str| last.is_some_and(|last| set.contains(last));
        self.seen.rotate_left(1);
        self.seen[3] = Some(char);
        let literal = self.escaped || matches!(quote, Quote::Single | Quote::Comment);
        if self.escaped {
            self.escaped = false;
            self.seen[3] = Some('x');
        } else if quote == Quote::Single {
            if char == '\'' {
                self.level().0 = Quote::None;
            }
        } else if quote == Quote::Comment {
            if char == '\n' {
                self.level().0 = Quote::None;
            }
        } else if char == '\\' {
            self.escaped = true;
            self.before = before;
            if self.backticks {
                self.lost = Some("a backslash inside backticks");
            } else if self.array.is_some() && quote == Quote::None {
                self.lost = Some("a backslash inside =(...)");
            }
        } else if char == '$' && last == Some('$') {
            self.seen[3] = Some('x');
        } else if char == '`' {
            self.backticks = !self.backticks;
            if quote == Quote::Double {
                self.lost = Some("backticks inside double quotes");
            }
        } else if char == '[' && last == Some('$') {
            self.lost = Some("$[...] arithmetic");
        } else if quote == Quote::Double {
            self.step_in_double(char, last);
        } else if char == '\'' || char == '"' {
            self.level().0 = if char == '"' { Quote::Double } else { Quote::Single };
            if char == '\'' && last == Some('$') {
                self.lost = Some("$'...' quoting");
            }
        } else if char == '#' && (last.is_none() || after(" \t\n;&|()")) {
            self.level().0 = Quote::Comment;
        } else if self.is_array_operator(char, last, depth) {
            self.lost = Some("an operator inside =(...)");
        } else if char == '<' && last == Some('<') {
            // In arithmetic it shifts bits.
            if self.arithmetic.is_none() {
                self.lost = Some("a here-document");
            }
        } else if char == '(' {
            let level = self.levels.len();
            if last == Some('(') && self.arithmetic.is_none() {
                self.arithmetic = Some((level, depth - 1));
            }
            if last == Some('=') && self.array.is_none() {
                self.array = Some((level, depth));
            }
            self.level().1 += 1;
        } else if char == ')' {
            if depth > 0 {
                self.level().1 -= 1;
            } else if self.levels.len() > 1 {
                self.levels.pop();
            }
        } else if char == '[' {
            if self.subscripts > 0 || last.is_some_and(is_name) || (self.array.is_some() && after(" \t\n(")) {
                self.subscripts += 1;
            }
        } else if char == ']' {
            self.subscripts = self.subscripts.saturating_sub(1);
        } else if char == '{' && last == Some('$') {
            self.expansions += 1;
        } else if char == '}' {
            self.expansions = self.expansions.saturating_sub(1);
            if last == Some(':') {
                self.lost = Some("a ${...} that ends in :");
            }
        } else if self.levels.len() > 1 && self.seen == ['c', 'a', 's', 'e'].map(Some) {
            // A case pattern ends with an unmatched parenthesis.
            self.lost = Some("case inside $(...) inside double quotes");
        }
        self.named = !literal && is_name(char) && (last == Some('$') || self.named);
        self.tilde =
            !literal && quote == Quote::None && (char == '~' || (self.tilde && !" \t\n/;|&()<>".contains(char)));
        if self.has_closed(self.arithmetic) {
            self.arithmetic = None;
        }
        if self.has_closed(self.array) {
            self.array = None;
        }
    }

    fn step_in_double(&mut self, char: char, last: Option<char>) {
        if char == '"' {
            self.level().0 = Quote::None;
            if self.braces > 0 {
                self.lost = Some("a quote inside ${...} inside double quotes");
            }
        } else if char == '(' && last == Some('$') {
            self.levels.push((Quote::None, 0));
        } else if char == '{' && last == Some('$') {
            self.braces += 1;
        } else if char == '}' && self.braces > 0 {
            self.braces -= 1;
            if last == Some(':') {
                self.lost = Some("a ${...} that ends in :");
            }
        }
    }

    fn is_array_operator(&self, char: char, last: Option<char>, depth: isize) -> bool {
        let Some((_, opened)) = self.array else {
            return false;
        };
        if self.subscripts > 0 {
            return ";|&<>()".contains(char);
        }
        depth == opened + 1 && ";|&<>(".contains(char) && !(char == '(' && last == Some('$'))
    }

    fn has_closed(&self, opened: Option<Opened>) -> bool {
        let level = self.levels.len();
        opened.is_some_and(|(at, depth)| level < at || (level == at && self.levels[level - 1].1 <= depth))
    }

    /// The quote a value here is inside. Fails where no escaping is safe.
    fn place(&self) -> Result<Quote> {
        let quote = self.levels[self.levels.len() - 1].0;
        let place = if let Some(lost) = self.lost {
            return Err(invalid(format!("a value cannot go after {lost} in a shell script")));
        } else if quote == Quote::Comment {
            "inside a comment in a shell script"
        } else if self.backticks {
            "inside backticks in a shell script. Use $(...) instead"
        } else if self.arithmetic.is_some() {
            "inside ((...)) arithmetic in a shell script"
        } else if self.subscripts > 0 {
            "inside [...] after a name in a shell script"
        } else if self.braces > 0 {
            "inside ${...} inside double quotes in a shell script"
        } else if self.expansions > 0 {
            "inside ${...} in a shell script"
        } else if self.escaped {
            "after a backslash in a shell script"
        } else if quote != Quote::Single && self.seen[3] == Some('$') {
            "after $ in a shell script"
        } else {
            return Ok(quote);
        };
        Err(invalid(format!("a value cannot go {place}")))
    }

    /// True if a plain word here could continue a variable's name or a `~` prefix.
    fn is_named(&self) -> bool {
        self.named || self.tilde || (self.levels[self.levels.len() - 1].0 == Quote::None && self.seen[3] == Some('}'))
    }
}

/// True if a plain word before this text would name the variable to assign, or the descriptor to redirect.
fn is_assigned(text: &str) -> bool {
    let text = text.replace("\\\n", "");
    let name = text.trim_start_matches(is_name);
    let number = text.trim_start_matches(|char: char| char.is_ascii_digit());
    name.starts_with(['=', '[']) || name.starts_with("+=") || number.starts_with(['<', '>'])
}

/// Escape text for where it lands. `named` is true where a plain word would read as part of a name.
fn word(text: &str, place: Quote, named: bool) -> Result<String> {
    let text = checked(text)?;
    match place {
        Quote::Single => Ok(in_quotes(text)),
        Quote::Double => {
            // Closing and opening the quotes again ends the name.
            let mut out = String::from(if named { "\"\"" } else { "" });
            for char in text.chars() {
                if matches!(char, '\\' | '"' | '$' | '`') {
                    out.push('\\');
                }
                out.push(char);
            }
            Ok(out)
        }
        _ if named => Ok(quoted(text)),
        _ => quote(text),
    }
}

/// Add one value, which is not a list, to the script. `rest` is the template's text right after it.
fn insert(out: &mut String, scanner: &mut Scanner, value: &Word<'_>, rest: &str) -> Result<()> {
    match value {
        Word::Raw(text) => {
            *out += text;
            scanner.feed(text);
        }
        Word::Text(text) => {
            let place = scanner.place()?;
            let named = scanner.is_named() || (place == Quote::None && is_assigned(rest));
            let added = word(text, place, named)?;
            if !added.is_empty() {
                scanner.feed("x");
            }
            *out += &added;
        }
        Word::List(_) => return Err(invalid("a list cannot go inside a list in a shell script")),
    }
    Ok(())
}

/// Build a script from the text around its values.
fn script(strings: &[String], values: &[&dyn ShellArg]) -> Result<String> {
    let mut scanner = Scanner::new();
    let mut out = strings[0].clone();
    scanner.feed(&out);
    for (value, rest) in values.iter().zip(&strings[1..]) {
        match value.shell_word() {
            Word::List(items) => {
                if scanner.place()? != Quote::None {
                    return Err(invalid("a list cannot go inside quotes in a shell script"));
                }
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push(' ');
                        scanner.feed(" ");
                    }
                    let rest = if index + 1 == items.len() { rest } else { "" };
                    insert(&mut out, &mut scanner, item, rest)?;
                }
            }
            value => insert(&mut out, &mut scanner, &value, rest)?,
        }
        out += rest;
        scanner.feed(rest);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NASTY: &str = "it's \"quoted\" $(touch /tmp/pwned) `id` ; rm -rf / \\ \n second line";

    fn built(strings: &[&str], values: &[&dyn ShellArg]) -> Result<String> {
        script(&strings.iter().map(ToString::to_string).collect::<Vec<_>>(), values)
    }

    #[test]
    fn quote_makes_one_word() {
        for (value, expected) in [
            ("plain-word_1.txt", "plain-word_1.txt"),
            ("", "''"),
            ("a b", "'a b'"),
            ("it's", r#"'it'"'"'s'"#),
            ("A=1", "'A=1'"),
            ("-n", "'-n'"),
            ("done", "'done'"),
        ] {
            assert_eq!(quote(value).unwrap(), expected);
        }
        assert_eq!(quote("a\0b").unwrap_err().code(), "invalid");
    }

    #[test]
    fn a_value_outside_quotes_is_one_quoted_word() {
        let expected = format!("printf %s {}", quote(NASTY).unwrap());
        assert_eq!(built(&["printf %s ", ""], &[&NASTY]).unwrap(), expected);
        assert_eq!(built(&["ls ", ""], &[&["a b", "c"]]).unwrap(), "ls 'a b' c");
        assert_eq!(built(&["ls ", ""], &[&raw("*.log")]).unwrap(), "ls *.log");
        assert_eq!(built(&["head -n ", ""], &[&7]).unwrap(), "head -n 7");
    }

    #[test]
    fn a_value_inside_quotes_is_escaped_for_them() {
        assert_eq!(
            built(&["echo \"", "\""], &[&"a\"$b`c\\"]).unwrap(),
            r#"echo "a\"\$b\`c\\""#
        );
        assert_eq!(built(&["echo '", "'"], &[&"it's"]).unwrap(), r#"echo 'it'"'"'s'"#);
        assert_eq!(
            built(&["echo \"$(printf %s ", ")\""], &[&"a b"]).unwrap(),
            "echo \"$(printf %s 'a b')\""
        );
        let error = built(&["echo \"", "\""], &[&["a", "b"]]).unwrap_err();
        assert!(error.to_string().contains("a list cannot go inside quotes"));
    }

    #[test]
    fn a_value_does_not_join_the_text_around_it() {
        for (strings, value, expected) in [
            (["echo \"$HOME", "\""], "abc", "echo \"$HOME\"\"abc\""),
            (["echo $HOME", ""], "abc", "echo $HOME'abc'"),
            (["", "=1 env"], "PATH", "'PATH'=1 env"),
            (["", "+=1"], "PATH", "'PATH'+=1"),
            (["echo ", ">out"], "2", "echo '2'>out"),
            (["echo {a,$x}", ""], "b", "echo {a,$x}'b'"),
            (["ls ~", ""], "root", "ls ~'root'"),
            (["ls ~/", ""], "docs", "ls ~/docs"),
            (["echo $HOME\\\n", ""], "abc", "echo $HOME\\\n'abc'"),
            (["", "\\\n=1 env"], "PATH", "'PATH'\\\n=1 env"),
            (["echo a \\\n ", ""], "b", "echo a \\\n b"),
        ] {
            assert_eq!(built(&strings, &[&value]).unwrap(), expected);
        }
    }

    #[test]
    fn a_value_is_refused_where_no_escaping_is_safe() {
        for strings in [
            ["echo \\", ""],
            ["echo $", ""],
            ["echo `echo ", "`"],
            ["# ", "\n"],
            ["echo a \\\n# ", "\n"],
            ["echo $\\\n", ""],
            ["cat <\\\n<EOF\n", "\nEOF"],
            ["echo \"$\\\n{X:-", "}\""],
            ["cat <<EOF\n", "\nEOF"],
            ["echo $'a' ", ""],
            ["echo \"${X:-", "}\""],
            ["echo ${X:", "}"],
            ["echo \"`echo \"", "\"`\""],
            ["echo \"$(case x in x) echo \"", "\";; esac)\""],
            ["echo $((", "))"],
            ["echo \"$((1 + ", "))\""],
            ["echo $(( '", "' ))"],
            ["((", "))"],
            ["echo $[", "]"],
            ["arr[", "]=1"],
            ["x=(a (b)); echo ", ""],
            ["x=(a [ ) b ]; echo ", ""],
            ["echo $(x=(a\\ b ", "))"],
            ["echo \"${x:}", "\""],
        ] {
            let error = built(&strings, &[&"x"]).expect_err(strings[0]);
            assert!(error.to_string().contains("a value cannot go"), "{strings:?}: {error}");
        }
        let none: [&str; 0] = [];
        let error = built(&["echo ", "#", ""], &[&none, &"x"]).unwrap_err();
        assert!(error.to_string().contains("inside a comment"));
        assert_eq!(
            built(&["i=$((1<<2)); echo ", ""], &[&"a b"]).unwrap(),
            "i=$((1<<2)); echo 'a b'"
        );
        assert_eq!(
            built(&["x=(a ", "); echo ", ""], &[&"b c", &"d"]).unwrap(),
            "x=(a 'b c'); echo d"
        );
    }

    #[test]
    fn raw_text_in_a_list_is_followed_like_any_other() {
        let error = built(&["echo ", " ", ""], &[&[raw("# note")], &"x\nid"]).unwrap_err();
        assert!(error.to_string().contains("inside a comment"));
        assert_eq!(
            built(&["echo ", " ", ""], &[&[raw("*.log"), raw("\"a b\"")], &"c d"]).unwrap(),
            "echo *.log \"a b\" 'c d'"
        );
        assert_eq!(built(&["echo ", ">out"], &[&["1", "2"]]).unwrap(), "echo 1 '2'>out");
        let error = built(&["echo ", ""], &[&[["a"]]]).unwrap_err();
        assert!(error.to_string().contains("a list cannot go inside a list"));
    }

    #[test]
    fn templates_split_at_placeholders_and_keep_escaped_braces() {
        assert_eq!(pieces("a {} b{}"), ["a ", " b", ""]);
        assert_eq!(pieces("${{HOME}} {{}} {}"), ["${HOME} {} ", ""]);
        check_template("${{HOME}} {{}} {} é", 1);
    }

    /// What a real shell reads back, where one is installed.
    #[test]
    fn a_shell_reads_each_value_back_unchanged() {
        for strings in [
            ["printf %s ", ""],
            ["printf %s \"", "\""],
            ["printf %s '", "'"],
            ["printf %s \"$(printf %s ", ")\""],
        ] {
            let text = built(&strings, &[&NASTY]).unwrap();
            let Ok(output) = std::process::Command::new("sh").args(["-c", &text]).output() else {
                return;
            };
            assert_eq!(String::from_utf8_lossy(&output.stdout), NASTY, "{text}");
        }
    }
}
