use std::cell::Cell;
use std::collections::VecDeque;
use std::ops::Range;

use rust_stemmers::{Algorithm, Stemmer};
use unicode_segmentation::UnicodeSegmentation;

use super::PageText;

const MAX_WORD_BYTES: usize = 4096;
const MAX_QUERY_WORDS: usize = 1024;
const MAX_WORK_BYTES: usize = 64 * 1024 * 1024;

pub struct EnglishStemQuery {
    words: Vec<String>,
    prefixes: Vec<usize>,
}

impl EnglishStemQuery {
    pub fn new(query: &str) -> Result<Self, &'static str> {
        if query.len() > MAX_WORD_BYTES {
            return Err("English stem queries must be at most 4096 bytes");
        }
        let words: Vec<_> = query.split_whitespace().collect();
        if words.is_empty() || words.len() > MAX_QUERY_WORDS || !words.iter().all(|word| english_word(word)) {
            return Err("Enter 1–1024 English words using ASCII letters and single internal apostrophes, separated by whitespace");
        }
        let stemmer = Stemmer::create(Algorithm::English);
        let words: Vec<String> = words.iter().map(|word| stemmer.stem(&word.to_ascii_lowercase()).into_owned()).collect();
        let mut prefixes = vec![0; words.len()];
        for i in 1..words.len() {
            let mut length = prefixes.get(i - 1).copied().unwrap_or(0);
            while length > 0 && words.get(i) != words.get(length) {
                length = prefixes.get(length - 1).copied().unwrap_or(0);
            }
            if words.get(i) == words.get(length) {
                length += 1;
            }
            if let Some(prefix) = prefixes.get_mut(i) {
                *prefix = length;
            }
        }
        Ok(Self { words, prefixes })
    }

    fn matches(&self, chars: &[char], limit: usize) -> Result<Vec<Range<usize>>, &'static str> {
        let source: String = chars.iter().collect();
        if source.unicode_words().any(|word| word.len() > MAX_WORD_BYTES) {
            return Err("English stem search cannot process a page containing a word longer than 4096 bytes");
        }
        let stemmer = Stemmer::create(Algorithm::English);
        let mut spans = VecDeque::new();
        let (mut previous_byte, mut previous_char, mut matched) = (0, 0, 0);
        let mut hits = Vec::new();
        for (byte, word) in source.unicode_word_indices() {
            let gap = source.get(previous_byte..byte).unwrap_or_default();
            let start = previous_char + gap.chars().count();
            let end = start + word.chars().count();
            previous_byte = byte + word.len();
            previous_char = end;
            if !gap.chars().all(char::is_whitespace) || !english_word(word) {
                matched = 0;
                spans.clear();
            }
            if !english_word(word) {
                continue;
            }
            spans.push_back(start..end);
            if spans.len() > self.words.len() {
                spans.pop_front();
            }
            let lower = word.to_ascii_lowercase();
            let stem = stemmer.stem(&lower);
            while matched > 0 && self.words.get(matched).is_none_or(|word| word.as_str() != stem.as_ref()) {
                matched = self.prefixes.get(matched - 1).copied().unwrap_or(0);
            }
            if self.words.get(matched).is_some_and(|word| word.as_str() == stem.as_ref()) {
                matched += 1;
            }
            if matched == self.words.len() {
                if let Some(first) = spans.front() {
                    hits.push(first.start..end);
                }
                if hits.len() == limit {
                    break;
                }
                matched = 0;
                spans.clear();
            }
        }
        Ok(hits)
    }
}

fn english_word(word: &str) -> bool {
    let bytes = word.as_bytes();
    !bytes.is_empty()
        && bytes.iter().enumerate().all(|(i, byte)| {
            byte.is_ascii_alphabetic()
                || (*byte == b'\''
                    && i.checked_sub(1).and_then(|p| bytes.get(p)).is_some_and(u8::is_ascii_alphabetic)
                    && bytes.get(i + 1).is_some_and(u8::is_ascii_alphabetic))
        })
}

impl PageText {
    pub fn find_stems_limited(&self, query: &EnglishStemQuery, limit: usize) -> Result<Vec<Range<usize>>, &'static str> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        // Worst-case UTF-8 bytes cover geometric growth of char/owner buffers, text and match spans.
        let bytes = self.glyphs.iter().try_fold(0usize, |n, glyph| n.checked_add(glyph.text.len())?.checked_add(1));
        if bytes.and_then(|n| n.checked_mul(128)).is_none_or(|charge| charge > MAX_WORK_BYTES) {
            return Err("English stem search exceeds the 64 MiB estimated page work budget");
        }
        let error = Cell::new(None);
        let hits = self.find_with(|chars| match query.matches(chars, limit) {
            Ok(hits) => hits,
            Err(message) => {
                error.set(Some(message));
                Vec::new()
            }
        });
        match error.get() {
            Some(message) => Err(message),
            None => Ok(hits),
        }
    }
}
