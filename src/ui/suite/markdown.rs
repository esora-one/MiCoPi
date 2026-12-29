//! Bounded, read-only UTF-8 previews. Only ATX headings outside fenced blocks
//! contribute to the outline. Links, HTML and code never trigger external work.
use std::io::Read;

const BYTE_LIMIT: usize = 1024 * 1024;
const LINE_LIMIT: usize = 32_768;
const HEADING_LIMIT: usize = 512;

#[derive(Debug)]
pub struct Heading {
    pub line: usize,
    pub parent: Option<usize>,
    pub depth: usize,
    pub title: String,
}

#[derive(Debug)]
pub struct Preview {
    pub name: String,
    pub lines: Vec<String>,
    pub headings: Vec<Heading>,
}

impl Preview {
    pub fn read(name: String, reader: impl Read) -> Result<Self, &'static str> {
        let mut bytes = Vec::new();
        reader
            .take(BYTE_LIMIT as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "Cannot read this Markdown file.")?;
        if bytes.len() > BYTE_LIMIT {
            return Err("Preview supports files up to 1 MiB.");
        }
        let text = std::str::from_utf8(&bytes)
            .ok()
            .filter(|s| !s.contains('\0'))
            .ok_or("Choose a UTF-8 Markdown file.")?;
        let mut lines = Vec::new();
        let mut headings = Vec::new();
        let mut ancestors: Vec<(usize, usize)> = Vec::new();
        let mut fence: Option<(char, usize)> = None;
        for (line, source) in text.trim_start_matches('\u{feff}').lines().enumerate() {
            if line >= LINE_LIMIT || source.len() > 16384 {
                return Err("Too many lines or a line is too long to preview.");
            }
            lines.push(source.to_owned());
            let trimmed = source.trim_start_matches(' ');
            if source.len() - trimmed.len() > 3 {
                continue;
            }
            if let Some((marker, count)) = fence {
                let rest = trimmed.trim_start_matches(marker);
                if trimmed.len() - rest.len() >= count && rest.trim().is_empty() {
                    fence = None;
                }
                continue;
            }
            if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
                let marker = trimmed.as_bytes()[0] as char;
                fence = Some((
                    marker,
                    trimmed.len() - trimmed.trim_start_matches(marker).len(),
                ));
                continue;
            }
            let rest = trimmed.trim_start_matches('#');
            let level = trimmed.len() - rest.len();
            if !(1..=6).contains(&level) || !rest.starts_with([' ', '\t']) {
                continue;
            }
            let title = rest.trim();
            let without_suffix = title.trim_end_matches('#');
            let title = if without_suffix.ends_with([' ', '\t']) {
                without_suffix.trim_end()
            } else {
                title
            };
            if title.is_empty() {
                continue;
            }
            if headings.len() >= HEADING_LIMIT {
                return Err("Preview supports up to 512 headings.");
            }
            while ancestors.last().is_some_and(|(l, _)| *l >= level) {
                ancestors.pop();
            }
            headings.push(Heading {
                line,
                parent: ancestors.last().map(|(_, i)| *i),
                depth: ancestors.len(),
                title: title.into(),
            });
            ancestors.push((level, headings.len() - 1));
        }
        Ok(Self {
            name,
            lines,
            headings,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn suite_heading_tree_keeps_user_text_and_skips_code() {
        let source = "\u{feff}# Act I\r\n### Scene 1 ###\n~~~rust\n# hidden\n~~~\n## 絵 #1\n    # indented\n# Act II\n#tag\n````\n```\n# hidden";
        let doc = Preview::read("story.md".into(), source.as_bytes()).unwrap();
        assert_eq!(doc.lines[1], "### Scene 1 ###");
        assert_eq!(
            doc.headings
                .iter()
                .map(|h| (h.line, h.parent, h.depth, h.title.as_str()))
                .collect::<Vec<_>>(),
            [
                (0, None, 0, "Act I"),
                (1, Some(0), 1, "Scene 1"),
                (5, Some(0), 1, "絵 #1"),
                (7, None, 0, "Act II")
            ]
        );
        assert!(Preview::read(String::new(), "plain text".as_bytes())
            .unwrap()
            .headings
            .is_empty());
    }
    #[test]
    fn suite_preview_rejects_invalid_or_unbounded_input() {
        for bytes in [
            vec![0xff],
            vec![0],
            vec![b'a'; BYTE_LIMIT + 1],
            vec![b'x'; 16385],
            vec![b'\n'; LINE_LIMIT + 1],
            b"# heading\n".repeat(HEADING_LIMIT + 1),
        ] {
            assert!(Preview::read(String::new(), bytes.as_slice()).is_err());
        }
    }
}
