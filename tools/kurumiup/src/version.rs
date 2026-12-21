use std::cmp::Ordering;

#[derive(Debug, Eq, PartialEq)]
enum Identifier {
    Number(String),
    Text(String),
}

impl Ord for Identifier {
    fn cmp(&self, other: &Self) -> Ordering {
        use Identifier::*;
        match (self, other) {
            (Number(a), Number(b)) => a.len().cmp(&b.len()).then_with(|| a.cmp(b)),
            (Number(_), Text(_)) => Ordering::Less,
            (Text(_), Number(_)) => Ordering::Greater,
            (Text(a), Text(b)) => a.cmp(b),
        }
    }
}
impl PartialOrd for Identifier {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Eq, PartialEq, Ord, PartialOrd)]
enum Stage {
    Pre(Vec<Identifier>),
    Stable,
}

#[derive(Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct Version([Identifier; 3], Stage);

fn number(s: &str) -> Option<Identifier> {
    (!s.is_empty() && (s == "0" || !s.starts_with('0')) && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| Identifier::Number(s.into()))
}

impl Version {
    pub fn parse(s: &str) -> Option<Self> {
        if s.len() > 128 {
            return None;
        }
        let (core, stage) = match s.split_once('-') {
            None => (s, Stage::Stable),
            Some((core, pre)) => {
                let mut ids = Vec::new();
                for id in pre.split('.') {
                    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                    {
                        return None;
                    }
                    ids.push(if id.bytes().all(|b| b.is_ascii_digit()) {
                        number(id)?
                    } else {
                        Identifier::Text(id.into())
                    });
                }
                (core, Stage::Pre(ids))
            }
        };
        let mut parts = core.split('.');
        let nums = [
            number(parts.next()?)?,
            number(parts.next()?)?,
            number(parts.next()?)?,
        ];
        parts.next().is_none().then_some(Self(nums, stage))
    }
}

#[test]
fn release_order() {
    let versions = [
        "1.0.0-alpha",
        "1.0.0-alpha.2",
        "1.0.0-alpha.10",
        "1.0.0-alpha.x",
        "1.0.0-rc",
        "1.0.0",
        "1.0.11",
        "1.2.0",
        "1.10.0",
        "2.0.0",
    ];
    for pair in versions.windows(2) {
        assert!(Version::parse(pair[0]).unwrap() < Version::parse(pair[1]).unwrap());
    }
    assert!(Version::parse(&format!("1.0.0-{}", "a".repeat(122))).is_some());
    assert!(Version::parse(&format!("1.0.0-{}", "a".repeat(123))).is_none());
}
