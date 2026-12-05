//! What a friction report quotes of what the agent wrote around a friction:
//! an excerpt, never past `EXCERPT_CHARS` characters (ADR 0001, Evidence).

/// The most characters of the agent's own text a friction's evidence quotes.
pub const EXCERPT_CHARS: usize = 300;

/// Up to `EXCERPT_CHARS` characters of what the agent wrote, cut at a
/// character, never inside one. Flux holds the bound: only `Excerpt::of`
/// makes one, and it keeps no character past the limit.
#[flux_rs::refined_by(chars: int)]
#[flux_rs::invariant(chars <= EXCERPT_CHARS)]
#[derive(Debug, PartialEq, Eq)]
pub struct Excerpt {
    text: String,
    #[field(usize[chars])]
    chars: usize,
}

impl Excerpt {
    /// The first `EXCERPT_CHARS` characters of `text`, or all of it when it
    /// is shorter.
    pub fn of(text: &str) -> Excerpt {
        let mut kept = String::new();
        let mut chars: usize = 0;
        for c in text.chars() {
            if chars >= EXCERPT_CHARS {
                break;
            }
            kept.push(c);
            chars += 1;
        }
        Excerpt::kept(kept, chars)
    }

    /// The only way to make an excerpt: Flux refuses one past the limit.
    #[flux_rs::sig(fn(String, chars: usize{chars <= EXCERPT_CHARS}) -> Excerpt[chars])]
    fn kept(text: String, chars: usize) -> Excerpt {
        Excerpt { text, chars }
    }

    /// The excerpt's text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// How many characters it kept.
    pub fn chars(&self) -> usize {
        self.chars
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_text_is_kept_whole() {
        let excerpt = Excerpt::of("read src/keep.rs");
        assert_eq!(excerpt.text(), "read src/keep.rs");
        assert_eq!(excerpt.chars(), 16);
    }

    #[test]
    fn a_long_text_is_cut_at_the_limit() {
        let text = "a".repeat(EXCERPT_CHARS + 1);
        let excerpt = Excerpt::of(&text);
        assert_eq!(excerpt.chars(), EXCERPT_CHARS);
        assert_eq!(excerpt.text(), &text[..EXCERPT_CHARS]);
    }

    #[test]
    fn a_text_of_the_limit_is_kept_whole() {
        let text = "a".repeat(EXCERPT_CHARS);
        assert_eq!(Excerpt::of(&text).text(), text);
    }

    #[test]
    fn it_cuts_at_a_character_not_a_byte() {
        let text = "读".repeat(EXCERPT_CHARS + 5);
        let excerpt = Excerpt::of(&text);
        assert_eq!(excerpt.chars(), EXCERPT_CHARS);
        assert_eq!(excerpt.text().chars().count(), EXCERPT_CHARS);
        assert_eq!(excerpt.text(), "读".repeat(EXCERPT_CHARS));
    }
}
