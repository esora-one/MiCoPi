//! Document-owned topic appearance, positions and directed cross-links.
use super::*;

pub const COORD_LIMIT: i32 = 131_072;
pub const MAX_LINKS: usize = 1024;
pub const MAX_LABEL: usize = 80;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Layout {
    #[default]
    Balanced,
    Right,
    Free,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    #[default]
    Rounded,
    Rectangle,
    Pill,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Size {
    Small,
    #[default]
    Normal,
    Large,
}

impl Size {
    pub fn scale(self) -> f32 {
        match self {
            Self::Small => 0.87,
            Self::Normal => 1.,
            Self::Large => 1.18,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Style {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stroke: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    pub shape: Shape,
    pub size: Size,
}

fn check_color(value: &Option<String>) -> Result<(), &'static str> {
    if value.as_ref().is_some_and(|s| {
        s.len() != 7 || !s.starts_with('#') || !s[1..].bytes().all(|b| b.is_ascii_hexdigit())
    }) {
        return Err("Use a six-digit #RRGGBB color.");
    }
    Ok(())
}

impl Style {
    pub(super) fn is_default(&self) -> bool {
        self == &Self::default()
    }

    pub(crate) fn validate(&self) -> Result<(), &'static str> {
        check_color(&self.fill)?;
        check_color(&self.stroke)?;
        check_color(&self.text)
    }
}

/// Center of a topic in map space, before viewport zoom and DPI scaling.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Position {
    pub x: i32,
    pub y: i32,
}

impl Position {
    pub(super) fn validate(self) -> Result<(), &'static str> {
        let span = -COORD_LIMIT..=COORD_LIMIT;
        if !span.contains(&self.x) || !span.contains(&self.y) {
            return Err("Topic center is outside the free canvas.");
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub from: u32,
    pub to: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

impl Link {
    pub(crate) fn validate(&self) -> Result<(), &'static str> {
        if self.from == self.to {
            return Err("Choose a different topic to link.");
        }
        if self.label.chars().count() > MAX_LABEL || self.label.chars().any(char::is_control) {
            return Err("Link labels must fit on one line of at most 80 characters.");
        }
        check_color(&self.color)
    }
}

impl Tree {
    pub fn links(&self) -> &[Link] {
        &self.links
    }

    pub fn layout(&self) -> Layout {
        self.layout
    }

    pub(crate) fn needs_v2(&self) -> bool {
        self.layout != Layout::Balanced
            || !self.links.is_empty()
            || self
                .nodes
                .iter()
                .any(|n| n.position.is_some() || !n.style.is_default())
    }

    pub(super) fn validate_links(&self, ids: &HashSet<u32>) -> Result<(), &'static str> {
        if self.links.len() > MAX_LINKS {
            return Err("A map can contain up to 1024 cross-links.");
        }
        let mut pairs = HashSet::new();
        let mut bytes = 0;
        for link in &self.links {
            link.validate()?;
            if !ids.contains(&link.from) || !ids.contains(&link.to) {
                return Err("Both ends of a link must exist.");
            }
            if !pairs.insert((link.from, link.to)) {
                return Err("These topics are already linked in this direction.");
            }
            bytes += link.label.len();
            if bytes > 64 * 1024 {
                return Err("Link labels exceed 64 KiB.");
            }
        }
        Ok(())
    }

    pub(crate) fn style(&mut self, id: u32, style: Style) -> Result<(), &'static str> {
        let i = self.index(id)?;
        self.nodes[i].style = style;
        Ok(())
    }

    pub(crate) fn position(
        &mut self,
        id: u32,
        center: Position,
        branch: bool,
    ) -> Result<(), &'static str> {
        if self.layout != Layout::Free {
            return Err("Switch to Free layout before moving a topic on the canvas.");
        }
        center.validate()?;
        let range = self.branch(id)?;
        let old = self.nodes[range.start].position.unwrap();
        for n in self.nodes[range]
            .iter_mut()
            .take(if branch { usize::MAX } else { 1 })
        {
            let at = n.position.as_mut().unwrap();
            at.x += center.x - old.x;
            at.y += center.y - old.y;
            at.validate()?;
        }
        Ok(())
    }

    pub(crate) fn add_link(&mut self, link: Link) {
        self.links.push(link);
    }

    pub(crate) fn change_link(
        &mut self,
        from: u32,
        to: u32,
        replacement: Option<Link>,
    ) -> Result<(), &'static str> {
        let i = self
            .links
            .iter()
            .position(|l| (l.from, l.to) == (from, to))
            .ok_or("Link not found.")?;
        if let Some(link) = replacement {
            self.links[i] = link;
        } else {
            self.links.remove(i);
        }
        Ok(())
    }
}
