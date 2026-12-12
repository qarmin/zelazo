//! Deterministic synthetic data and the scripted "user" shared by all spikes.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ok,
    Warn,
    Error,
    Idle,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Ok => "OK",
            Status::Warn => "WARN",
            Status::Error => "ERROR",
            Status::Idle => "IDLE",
        }
    }
    /// RGB tint used for the status chip.
    pub fn rgb(self) -> [u8; 3] {
        match self {
            Status::Ok => [46, 160, 67],
            Status::Warn => [210, 153, 34],
            Status::Error => [218, 54, 51],
            Status::Idle => [110, 118, 129],
        }
    }
}

#[derive(Clone, Debug)]
pub struct Row {
    pub id: usize,
    pub name: String,
    pub value: f64,
    pub status: Status,
    pub progress: f32,
}

fn mix(mut x: u64) -> u64 {
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51afd7ed558ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ceb9fe1a85ec53);
    x ^ (x >> 33)
}

/// Row `i` computed on the fly: toolkits may materialise all rows or compute lazily, both are legal.
pub fn row(i: usize) -> Row {
    let h = mix(i as u64 + 1);
    Row {
        id: i,
        name: format!("item-{:07}-{:04x}", i, h & 0xffff),
        value: (h >> 16) as f64 % 100_000.0 / 100.0,
        status: match (h >> 8) & 3 {
            0 => Status::Ok,
            1 => Status::Warn,
            2 => Status::Error,
            _ => Status::Idle,
        },
        progress: ((h >> 40) % 1000) as f32 / 1000.0,
    }
}

/// Source-code-like text of about `bytes` bytes, ~50 bytes per line on average, deterministic.
pub fn text(bytes: usize) -> String {
    const WORDS: [&str; 16] = [
        "let", "fn", "struct", "impl", "match", "return", "value", "buffer", "frame", "stream", "Result", "Option",
        "unsafe", "async", "await", "self",
    ];
    let mut out = String::with_capacity(bytes + 128);
    let mut n = 0u64;
    while out.len() < bytes {
        n += 1;
        let h = mix(n);
        let indent = (h & 3) as usize * 4;
        out.push_str(&" ".repeat(indent));
        let words = 3 + (h >> 4) % 6;
        for w in 0..words {
            let k = mix(h.wrapping_add(w)) as usize;
            out.push_str(WORDS[k % WORDS.len()]);
            out.push(if w + 1 == words { ';' } else { ' ' });
        }
        out.push_str(&format!(" // line {n} é ż 日本\n"));
    }
    out
}

/// Scripted scroll position in [0,1] at `t` seconds: 6 s down, 6 s back up, repeating. Constant speed.
pub fn scroll_fraction(t: f64) -> f64 {
    let p = (t / 6.0) % 2.0;
    if p <= 1.0 { p } else { 2.0 - p }
}

/// Characters typed by the scripted user at 20 chars/s into the middle of the document during the "typing" phase.
pub const TYPING_TEXT: &str = "fn typed_by_script() { let x = 42; /* zażółć gęślą jaźń */ }";
pub const TYPING_CPS: f64 = 20.0;
