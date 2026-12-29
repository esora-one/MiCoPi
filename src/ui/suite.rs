//! Product navigation is independent of Paint's named dock layouts and document IDs.
pub mod markdown;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Destination {
    Home,
    Paint,
    Flow,
    Note,
}

impl Destination {
    pub const ALL: [Self; 4] = [Self::Home, Self::Paint, Self::Flow, Self::Note];

    pub fn id(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Paint => "paint",
            Self::Flow => "flow",
            Self::Note => "note",
        }
    }

    pub fn parse(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|dest| dest.id() == id)
    }

    pub fn startup(args: &[String]) -> Self {
        let has = |flag| args.iter().any(|arg| arg == flag);
        if has("--preview-settings") || has("--preview-bindings") {
            return Self::Paint;
        }
        if let Some(pair) = args.windows(2).find(|pair| pair[0] == "--product") {
            return Self::parse(&pair[1]).unwrap_or(Self::Home);
        }
        // Preserve existing capture and isolated automation launches.
        if has("--preview") || (has("--config-dir") && has("--plugins")) {
            Self::Paint
        } else {
            Self::Home
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Destination::*;

    #[test]
    fn suite_startup_respects_explicit_products_and_existing_automation() {
        let start = |line: &str| {
            super::Destination::startup(
                &line
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect::<Vec<_>>(),
            )
        };
        assert_eq!(start("micopi"), Home);
        assert_eq!(start("micopi --config-dir profile"), Home);
        assert_eq!(start("micopi --plugins p --config-dir profile"), Paint);
        assert_eq!(start("micopi --preview a.png"), Paint);
        assert_eq!(start("micopi --product note --preview-bindings"), Paint);
        assert_eq!(start("micopi --product unknown"), Home);
        for dest in super::Destination::ALL {
            assert_eq!(
                start(&format!("micopi --preview a.png --product {}", dest.id())),
                dest
            );
        }
    }
}
