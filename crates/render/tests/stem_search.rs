use pdfcraft_render::text::{EnglishStemQuery, PageText, TextGlyph};

fn page(value: &str) -> PageText {
    let glyphs = value.chars().map(|c| TextGlyph { text: c.to_string(), rect: [0.0; 4], quad: [[0.0; 2]; 4], direction: [1.0, 0.0] }).collect();
    PageText { glyphs, line_of: vec![0; value.chars().count()], space_before: vec![false; value.chars().count()] }
}

fn found(text: &str, query: &str) -> Vec<String> {
    let p = page(text);
    p.find_stems_limited(&EnglishStemQuery::new(query).unwrap(), usize::MAX).unwrap().into_iter().map(|r| p.text_of(r)).collect()
}

#[test]
fn english_stems_preserve_complete_original_words_and_literal_search() {
    assert!(page("runs").find("running").is_empty());
    assert_eq!(found("runs RUNNING runner", "running"), ["runs", "RUNNING"]);
    assert_eq!(found("connections connected connection disconnected", "connect"), ["connections", "connected", "connection"]);
    assert_eq!(found("skies sky dying die", "sky"), ["skies", "sky"]);
    assert_eq!(found("children child's children’s", "child"), ["child's"]);
}

#[test]
fn phrases_cross_whitespace_but_not_punctuation_or_foreign_words() {
    assert_eq!(found("connected\npeople connected, people connected-people", "connect people"), ["connected\npeople"]);
    for text in ["cafe\u{301}", "café", "connect東京", "東京connect", "connect_id", "connect123", "connect’s"] {
        assert!(found(text, "connect").is_empty(), "{text}");
    }
    assert!(found("cafe\u{301}", "cafe").is_empty());
    assert_eq!(found("connected, connections; connect", "connect"), ["connected", "connections", "connect"]);
}

#[test]
fn phrase_prefixes_limits_and_layout_gaps_keep_full_glyph_owners() {
    let q = EnglishStemQuery::new("run running runs").unwrap();
    let p = page("run run run run run run");
    assert_eq!(p.find_stems_limited(&q, 1).unwrap(), vec![0..11]);
    assert_eq!(p.find_stems_limited(&q, 0).unwrap(), Vec::new());
    assert_eq!(p.find_stems_limited(&q, usize::MAX).unwrap(), vec![0..11, 12..23]);
    let mut p = page("connections people");
    p.glyphs.get_mut(0).unwrap().text = "con".into();
    p.glyphs.drain(1..3);
    p.line_of.clear();
    p.space_before.clear();
    assert_eq!(p.find_stems_limited(&EnglishStemQuery::new("connect people").unwrap(), 10).unwrap(), vec![0..16]);
    let mut p = page("connectedpeople");
    p.line_of.iter_mut().skip(9).for_each(|line| *line = 1);
    assert_eq!(p.find_stems_limited(&EnglishStemQuery::new("connect people").unwrap(), 10).unwrap(), vec![0..15]);
}

#[test]
fn invalid_queries_and_oversized_pages_are_explicit_errors() {
    for query in ["", " ", "café", "connect, people", "'child", "child'", "child''s", "child’s", "connect_id"] {
        assert!(EnglishStemQuery::new(query).is_err(), "{query}");
    }
    assert!(EnglishStemQuery::new(&"a".repeat(4097)).is_err());
    assert!(EnglishStemQuery::new(&"a ".repeat(1025)).is_err());
    let q = EnglishStemQuery::new("connect").unwrap();
    assert!(page(&"a".repeat(4097)).find_stems_limited(&q, 1).unwrap_err().contains("word longer"));
    let mut oversized = page("a");
    oversized.glyphs.get_mut(0).unwrap().text = "a".repeat(524_288);
    assert!(oversized.find_stems_limited(&q, 1).unwrap_err().contains("work budget"));
}
