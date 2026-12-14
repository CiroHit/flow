use std::io::IsTerminal;

fn use_color() -> bool {
    std::env::var_os("NO_COLOR").is_none() && std::io::stdout().is_terminal()
}

fn wrap(code: &str, text: &str) -> String {
    if use_color() {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.to_string()
    }
}

pub fn banner(text: &str) -> String {
    wrap("1;36", text)
}

pub fn step(text: &str) -> String {
    wrap("1;35", text)
}

pub fn tool(text: &str) -> String {
    wrap("36", text)
}

pub fn ok(text: &str) -> String {
    wrap("1;32", text)
}

pub fn warn(text: &str) -> String {
    wrap("33", text)
}

pub fn err(text: &str) -> String {
    wrap("1;31", text)
}

pub fn dim(text: &str) -> String {
    wrap("2", text)
}

pub fn bold(text: &str) -> String {
    wrap("1", text)
}

pub fn heading(text: &str) -> String {
    wrap("1;33", text)
}

pub fn code(text: &str) -> String {
    wrap("33", text)
}

pub fn accent(text: &str) -> String {
    wrap("1;35", text)
}
