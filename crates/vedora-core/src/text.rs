//! Which code page a text file is written in, when it does not say.

use chardetng::{EncodingDetector, Iso2022JpDetection, Utf8Detection};
use encoding_rs::Encoding;

/// How much of a file the guess is made from.
pub const SAMPLE: usize = 64 * 1024;

/// The label of the code page `head` is in, or None where UTF-8 or its byte order mark settles it.
pub fn guess(head: &[u8]) -> Option<&'static str> {
    if Encoding::for_bom(head).is_some() || head.is_ascii() || nearly_utf8(head) {
        return None;
    }
    let found = detect(head);
    (found != encoding_rs::UTF_8).then(|| found.name())
}

/// UTF-8 all through, but for a character cut in two at the end of the sample.
fn nearly_utf8(head: &[u8]) -> bool {
    match std::str::from_utf8(head) {
        Ok(_) => true,
        Err(e) => e.error_len().is_none() && head.len() - e.valid_up_to() < 4,
    }
}

fn detect(bytes: &[u8]) -> &'static Encoding {
    let mut d = EncodingDetector::new(Iso2022JpDetection::Allow);
    d.feed(bytes, true);
    d.guess(None, Utf8Detection::Allow)
}

/// The names in an archive, which older tools wrote in the code page of the computer they ran on.
/// Judged together, since one short name is too little to go on. `label` is the reader's own
/// choice, which wins.
pub fn decode_names(raw: &[Vec<u8>], label: Option<&str>) -> Vec<String> {
    let chosen = label.and_then(|l| Encoding::for_label(l.as_bytes()));
    let encoding = chosen.unwrap_or_else(|| {
        let mut all = Vec::new();
        for name in raw.iter().filter(|n| !n.is_ascii()) {
            all.extend_from_slice(name);
            all.push(b'\n');
        }
        if std::str::from_utf8(&all).is_ok() { encoding_rs::UTF_8 } else { detect(&all) }
    });
    raw.iter()
        .map(|n| match std::str::from_utf8(n) {
            Ok(s) if chosen.is_none() || n.is_ascii() => s.to_string(),
            _ => encoding.decode_without_bom_handling(n).0.into_owned(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf8_needs_no_guess() {
        assert_eq!(guess(b"plain"), None);
        assert_eq!(guess("héllo wörld".as_bytes()), None);
        assert_eq!(guess(&"数据".as_bytes()[..5]), None);
        assert_eq!(guess(b"\xFF\xFEa\0"), None);
    }

    #[test]
    fn older_code_pages_are_recognised() {
        let (gbk, _, _) = encoding_rs::GBK.encode("这是一个用旧编码保存的中文文本文件，里面有很多常用的汉字。");
        assert_eq!(guess(&gbk), Some("GBK"));
        let (cyr, _, _) = encoding_rs::WINDOWS_1251.encode("Это обычный текст на русском языке, сохранённый в старой кодировке.");
        assert_eq!(guess(&cyr), Some("windows-1251"));
    }

    #[test]
    fn names_can_be_forced() {
        let (sjis, _, _) = encoding_rs::SHIFT_JIS.encode("日本語");
        assert_eq!(decode_names(&[sjis.to_vec()], Some("shift_jis")), ["日本語"]);
        assert_eq!(decode_names(&[b"a.txt".to_vec()], None), ["a.txt"]);
    }
}
