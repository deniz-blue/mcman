use std::{cmp::Ordering, fmt};

use mcman_jar::{MetadataFile, VersionRange};
use mvn_version::ComparableVersion;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionRule(Rule);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Rule {
    Any,
    AnyOf(Vec<Rule>),
    AllOf(Vec<Rule>),
    Compare(VersionOperator, VersionBound),
    Interval {
        lower: Option<Bound>,
        upper: Option<Bound>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VersionOperator {
    Equal,
    AtLeast,
    Above,
    AtMost,
    Below,
    SameMinor,
    SameMajor,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Bound {
    version: String,
    inclusive: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum VersionBound {
    Semantic(SemanticVersion),
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SemanticVersion {
    components: Vec<Option<u64>>,
    prerelease: Option<String>,
    written: String,
}

impl VersionRule {
    pub fn written_in(file: MetadataFile, range: &VersionRange) -> Result<Self, String> {
        Ok(Self(written_rule(file, range)?))
    }

    pub fn maven(range: &str) -> Result<Self, String> {
        let compact: String = range.chars().filter(|c| !c.is_whitespace()).collect();

        maven_rule(&compact)
            .map(Self)
            .ok_or_else(|| format!("bad version range `{range}`"))
    }

    pub fn accepts(&self, version: &str) -> bool {
        self.0.accepts(version)
    }

    pub fn needs_newer_than(&self, version: &str) -> bool {
        self.0.needs_newer_than(version)
    }

    pub fn accepts_anything(&self) -> bool {
        self.0 == Rule::Any
    }
}

impl fmt::Display for VersionRule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.in_words())
    }
}

impl Rule {
    fn in_words(&self) -> String {
        let each = |rules: &[Rule]| rules.iter().map(Rule::in_words).collect::<Vec<_>>();

        match self {
            Self::Any => "any version".to_owned(),
            Self::AnyOf(rules) => {
                let alternatives = each(rules);
                let is_long = |alternative: &String| {
                    alternative.contains(", ") || alternative.contains(" or ")
                };
                let joint = if alternatives.iter().any(is_long) {
                    ", or "
                } else {
                    " or "
                };

                alternatives.join(joint)
            }
            Self::AllOf(rules) => each(rules).join(", "),
            Self::Compare(comparison, reference) => comparison.in_words(reference),
            Self::Interval {
                lower: Some(lower),
                upper: Some(upper),
            } if lower == upper && lower.inclusive => format!("exactly {}", lower.version),
            Self::Interval { lower, upper } => {
                let lower = lower.as_ref().map(|bound| {
                    if bound.inclusive {
                        format!("{} or newer", bound.version)
                    } else {
                        format!("newer than {}", bound.version)
                    }
                });
                let upper = upper.as_ref().map(|bound| {
                    if bound.inclusive {
                        format!("{} or older", bound.version)
                    } else {
                        format!("below {}", bound.version)
                    }
                });

                lower
                    .into_iter()
                    .chain(upper)
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        }
    }

    fn accepts(&self, version: &str) -> bool {
        match self {
            Self::Any => true,
            Self::AnyOf(rules) => rules.iter().any(|rule| rule.accepts(version)),
            Self::AllOf(rules) => rules.iter().all(|rule| rule.accepts(version)),
            Self::Compare(comparison, reference) => comparison.holds(version, reference),
            Self::Interval { lower, upper } => {
                let version = ComparableVersion::new(version);
                let above = lower.as_ref().is_none_or(|bound| {
                    let order = version.cmp(&ComparableVersion::new(&bound.version));
                    order.is_gt() || bound.inclusive && order.is_eq()
                });
                let below = upper.as_ref().is_none_or(|bound| {
                    let order = version.cmp(&ComparableVersion::new(&bound.version));
                    order.is_lt() || bound.inclusive && order.is_eq()
                });

                above && below
            }
        }
    }

    fn needs_newer_than(&self, version: &str) -> bool {
        match self {
            Self::AnyOf(rules) => rules.iter().all(|rule| rule.needs_newer_than(version)),
            Self::AllOf(rules) => rules.iter().any(|rule| rule.needs_newer_than(version)),
            Self::Any | Self::Compare(VersionOperator::AtMost | VersionOperator::Below, _) => false,
            Self::Compare(_, reference) => {
                !self.accepts(version)
                    && match (SemanticVersion::parse(version), reference) {
                        (Some(ours), VersionBound::Semantic(theirs)) => {
                            ours.compare(theirs).is_le()
                        }
                        _ => false,
                    }
            }
            Self::Interval { lower, .. } => lower.as_ref().is_some_and(|bound| {
                !self.accepts(version)
                    && ComparableVersion::new(version) <= ComparableVersion::new(&bound.version)
            }),
        }
    }
}

impl VersionOperator {
    fn in_words(self, reference: &VersionBound) -> String {
        let version = reference.written().trim_end_matches('-');
        let below_next = |index| match reference {
            VersionBound::Semantic(semantic) => format!(
                "{version} or newer, below {}",
                semantic.raised(index).written
            ),
            VersionBound::Text(_) => format!("exactly {version}"),
        };

        match self {
            Self::Equal => format!("exactly {version}"),
            Self::AtLeast => format!("{version} or newer"),
            Self::Above => format!("newer than {version}"),
            Self::AtMost => format!("{version} or older"),
            Self::Below => format!("below {version}"),
            Self::SameMinor => below_next(1),
            Self::SameMajor => below_next(0),
        }
    }

    fn holds(self, version: &str, reference: &VersionBound) -> bool {
        let inclusive = !matches!(self, Self::Above | Self::Below);
        let (Some(ours), VersionBound::Semantic(theirs)) =
            (SemanticVersion::parse(version), reference)
        else {
            return inclusive && version == reference.written();
        };
        let order = ours.compare(theirs);

        match self {
            Self::Equal => order.is_eq(),
            Self::AtLeast => order.is_ge(),
            Self::Above => order.is_gt(),
            Self::AtMost => order.is_le(),
            Self::Below => order.is_lt(),
            Self::SameMinor => {
                order.is_ge()
                    && ours.component(0) == theirs.component(0)
                    && ours.component(1) == theirs.component(1)
            }
            Self::SameMajor => order.is_ge() && ours.component(0) == theirs.component(0),
        }
    }
}

impl VersionBound {
    fn read(text: &str) -> Self {
        match SemanticVersion::parse_with_wildcards(text) {
            Some(version) => Self::Semantic(version),
            None => Self::Text(text.to_owned()),
        }
    }

    fn written(&self) -> &str {
        match self {
            Self::Semantic(version) => &version.written,
            Self::Text(text) => text,
        }
    }
}

impl SemanticVersion {
    fn parse(text: &str) -> Option<Self> {
        let version = Self::parse_with_wildcards(text)?;

        version
            .components
            .iter()
            .all(Option::is_some)
            .then_some(version)
    }

    fn parse_with_wildcards(text: &str) -> Option<Self> {
        let without_build = text.split_once('+').map_or(text, |(version, _)| version);
        let (core, prerelease) = match without_build.split_once('-') {
            Some((core, prerelease)) => (core, Some(prerelease)),
            None => (without_build, None),
        };
        let valid_prerelease = prerelease.is_none_or(|prerelease| {
            prerelease.is_empty()
                || prerelease.split('.').all(|part| {
                    !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
                })
        });
        let components = core
            .split('.')
            .map(|part| match part {
                "x" | "X" | "*" => Some(None),
                _ => part.parse().ok().map(Some),
            })
            .collect::<Option<Vec<Option<u64>>>>()?;
        let starts_with_number = components.first().is_some_and(Option::is_some);

        (valid_prerelease && starts_with_number).then(|| Self {
            components,
            prerelease: prerelease.map(str::to_owned),
            written: text.to_owned(),
        })
    }

    fn component(&self, index: usize) -> u64 {
        self.components.get(index).copied().flatten().unwrap_or(0)
    }

    fn compare(&self, other: &Self) -> Ordering {
        let length = self.components.len().max(other.components.len());
        let core = (0..length)
            .map(|index| self.component(index).cmp(&other.component(index)))
            .find(|order| order.is_ne());

        core.unwrap_or_else(|| match (&self.prerelease, &other.prerelease) {
            (None, None) => Ordering::Equal,
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (Some(ours), Some(theirs)) => compare_prereleases(ours, theirs),
        })
    }

    fn raised(&self, index: usize) -> Self {
        let mut components: Vec<u64> = (0..=index).map(|held| self.component(held)).collect();
        components[index] += 1;
        let written: Vec<String> = components.iter().map(u64::to_string).collect();

        Self {
            written: written.join("."),
            components: components.into_iter().map(Some).collect(),
            prerelease: None,
        }
    }
}

fn compare_prereleases(ours: &str, theirs: &str) -> Ordering {
    let mut ours = ours.split('.').filter(|part| !part.is_empty());
    let mut theirs = theirs.split('.').filter(|part| !part.is_empty());

    loop {
        let (ours, theirs) = match (ours.next(), theirs.next()) {
            (Some(ours), Some(theirs)) => (ours, theirs),
            (ours, theirs) => return ours.is_some().cmp(&theirs.is_some()),
        };
        let is_number = |part: &str| part.chars().all(|c| c.is_ascii_digit());
        let order = match (is_number(ours), is_number(theirs)) {
            (true, true) => ours.len().cmp(&theirs.len()).then(ours.cmp(theirs)),
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            (false, false) => ours.cmp(theirs),
        };

        if order.is_ne() {
            return order;
        }
    }
}

fn any_of(mut rules: Vec<Rule>) -> Rule {
    match rules.len() {
        0 => Rule::Any,
        1 => rules.remove(0),
        _ if rules.contains(&Rule::Any) => Rule::Any,
        _ => Rule::AnyOf(rules),
    }
}

fn all_of(mut rules: Vec<Rule>) -> Rule {
    rules.retain(|rule| *rule != Rule::Any);

    match rules.len() {
        0 => Rule::Any,
        1 => rules.remove(0),
        _ => Rule::AllOf(rules),
    }
}

fn split_operator(term: &str) -> (Option<VersionOperator>, &str) {
    const OPERATORS: [(&str, VersionOperator); 7] = [
        (">=", VersionOperator::AtLeast),
        ("<=", VersionOperator::AtMost),
        (">", VersionOperator::Above),
        ("<", VersionOperator::Below),
        ("=", VersionOperator::Equal),
        ("~", VersionOperator::SameMinor),
        ("^", VersionOperator::SameMajor),
    ];

    OPERATORS
        .iter()
        .find_map(|(symbol, comparison)| {
            let version = term.strip_prefix(symbol)?;
            Some((Some(*comparison), version))
        })
        .unwrap_or((None, term))
}

fn fabric_predicate(predicate: &str) -> Result<Rule, String> {
    let terms = predicate
        .split(' ')
        .map(str::trim)
        .filter(|term| !term.is_empty() && *term != "*")
        .map(fabric_term)
        .collect::<Result<Vec<_>, _>>()?;

    Ok(all_of(terms))
}

fn fabric_term(term: &str) -> Result<Rule, String> {
    let (operator, written) = split_operator(term);
    let comparison = operator.unwrap_or(VersionOperator::Equal);

    match VersionBound::read(written) {
        VersionBound::Semantic(version) if version.components.contains(&None) => {
            if comparison != VersionOperator::Equal {
                return Err(format!("bad version `{term}`"));
            }

            Ok(wildcard_rule(&version))
        }
        reference => Ok(Rule::Compare(comparison, reference)),
    }
}

fn wildcard_rule(version: &SemanticVersion) -> Rule {
    let fixed = version
        .components
        .iter()
        .take_while(|component| component.is_some())
        .count();
    let mut floor = version.clone();
    floor.components.truncate(fixed);
    floor.prerelease = Some(String::new());
    let parts: Vec<String> = (0..fixed)
        .map(|index| floor.component(index).to_string())
        .collect();
    floor.written = parts.join(".");

    match fixed {
        1 => Rule::Compare(VersionOperator::SameMajor, VersionBound::Semantic(floor)),
        2 => Rule::Compare(VersionOperator::SameMinor, VersionBound::Semantic(floor)),
        _ => {
            let mut ceiling = floor.raised(fixed - 1);
            ceiling.prerelease = Some(String::new());

            all_of(vec![
                Rule::Compare(VersionOperator::AtLeast, VersionBound::Semantic(floor)),
                Rule::Compare(VersionOperator::Below, VersionBound::Semantic(ceiling)),
            ])
        }
    }
}

fn written_rule(file: MetadataFile, range: &VersionRange) -> Result<Rule, String> {
    let each = |ranges: &[VersionRange]| {
        ranges
            .iter()
            .map(|range| written_rule(file, range))
            .collect::<Result<Vec<_>, _>>()
    };

    Ok(match range {
        VersionRange::Written(written) => match file {
            MetadataFile::FabricModJson => fabric_predicate(written)?,
            MetadataFile::QuiltModJson => quilt_specifier(written),
            MetadataFile::NeoForgeModsToml | MetadataFile::ForgeModsToml => {
                VersionRule::maven(written)?.0
            }
            _ => Rule::Any,
        },
        VersionRange::AnyOf(ranges) => any_of(each(ranges)?),
        VersionRange::AllOf(ranges) => all_of(each(ranges)?),
    })
}

fn quilt_specifier(specifier: &str) -> Rule {
    if specifier == "*" {
        return Rule::Any;
    }

    let (operator, written) = split_operator(specifier);
    let reference = VersionBound::read(written);
    let VersionBound::Semantic(version) = &reference else {
        return Rule::Compare(operator.unwrap_or(VersionOperator::Equal), reference);
    };
    if version.components.contains(&None) {
        let mut floor = version.clone();
        floor.components.retain(Option::is_some);
        let ceiling = floor.raised(floor.components.len() - 1);
        floor.written = written.trim_end_matches(".x").to_owned();

        return between(floor, ceiling);
    }

    let floor = version.clone();
    match operator {
        None | Some(VersionOperator::SameMajor) => between(floor.clone(), floor.raised(0)),
        Some(VersionOperator::SameMinor) => between(floor.clone(), floor.raised(1)),
        Some(comparison) => Rule::Compare(comparison, reference),
    }
}

fn between(floor: SemanticVersion, ceiling: SemanticVersion) -> Rule {
    all_of(vec![
        Rule::Compare(VersionOperator::AtLeast, VersionBound::Semantic(floor)),
        Rule::Compare(VersionOperator::Below, VersionBound::Semantic(ceiling)),
    ])
}

fn maven_rule(range: &str) -> Option<Rule> {
    if !range.starts_with(['[', '(']) {
        return Some(Rule::Any);
    }

    let mut rest = range;
    let mut intervals = Vec::new();

    while !rest.is_empty() {
        let lower_inclusive = match rest.chars().next()? {
            '[' => true,
            '(' => false,
            _ => return None,
        };
        let end = rest.find([']', ')'])?;
        let upper_inclusive = rest[end..].starts_with(']');
        let inside = &rest[1..end];
        let bound = |version: &str, inclusive| {
            (!version.is_empty()).then(|| Bound {
                version: version.to_owned(),
                inclusive,
            })
        };

        let interval = match inside.split_once(',') {
            Some((lower, upper)) => {
                let lower = bound(lower, lower_inclusive);
                let upper = bound(upper, upper_inclusive);

                match (&lower, &upper) {
                    (None, None) => Rule::Any,
                    _ => Rule::Interval { lower, upper },
                }
            }
            None if lower_inclusive && upper_inclusive && !inside.is_empty() => Rule::Interval {
                lower: bound(inside, true),
                upper: bound(inside, true),
            },
            None => return None,
        };
        intervals.push(interval);

        rest = &rest[end + 1..];
        rest = rest.strip_prefix(',').unwrap_or(rest);
    }

    Some(any_of(intervals))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(file: MetadataFile, predicates: &[&str]) -> VersionRule {
        let written = predicates.iter();
        let written = written.map(|predicate| VersionRange::Written((*predicate).to_owned()));

        VersionRule::written_in(file, &VersionRange::AnyOf(written.collect())).unwrap()
    }

    fn fabric(predicate: &str) -> VersionRule {
        read(MetadataFile::FabricModJson, &[predicate])
    }

    fn quilt(specifier: &str) -> VersionRule {
        read(MetadataFile::QuiltModJson, &[specifier])
    }

    fn maven(range: &str) -> VersionRule {
        VersionRule::maven(range).unwrap()
    }

    fn check(rule: &VersionRule, accepted: &[&str], refused: &[&str]) {
        for version in accepted {
            assert!(rule.accepts(version), "{rule} should accept {version}");
        }
        for version in refused {
            assert!(!rule.accepts(version), "{rule} should refuse {version}");
        }
    }

    #[test]
    fn fabric_predicates() {
        check(&fabric("*"), &["1", "anything"], &[]);
        check(
            &fabric(">=0.5.8"),
            &["0.5.8", "0.5.8+mc1.21", "0.6"],
            &["0.5.7", "0.5.8-beta.1"],
        );
        check(
            &fabric(">=1.21- <1.21.2-"),
            &["1.21", "1.21.1"],
            &["1.21.2"],
        );
        check(&fabric("1.21.x"), &["1.21", "1.21.4"], &["1.22", "1.20.6"]);
        check(&fabric("~1.21"), &["1.21.1"], &["1.22"]);
        check(&fabric("^0.5"), &["0.9"], &["1.0", "0.4"]);
        check(&fabric("1.21"), &["1.21", "1.21.0"], &["1.21.1"]);
        check(&fabric("mc1.21-2"), &["mc1.21-2"], &["mc1.21-3"]);
        check(
            &fabric(">=2.0.0-alpha.3"),
            &["2.0.0-alpha.10"],
            &["2.0.0-alpha.2"],
        );
    }

    #[test]
    fn quilt_specifiers() {
        check(
            &quilt("1.21"),
            &["1.21", "1.21.1", "1.22"],
            &["2.0", "1.20"],
        );
        check(&quilt("=1.21"), &["1.21"], &["1.21.1"]);
        check(&quilt("1.21.x"), &["1.21.9"], &["1.22"]);
        check(&quilt("~1.21.1"), &["1.21.4"], &["1.22", "1.21"]);
    }

    #[test]
    fn maven_ranges() {
        check(&maven("[1.21,)"), &["1.21", "1.21.1"], &["1.20.6"]);
        check(&maven("[1.21, 1.22)"), &["1.21.1"], &["1.22"]);
        check(&maven("(1.0,2.0]"), &["2.0", "1.5"], &["1.0"]);
        check(&maven("(,)"), &["1", "99"], &[]);
        check(&maven("[1.21.1]"), &["1.21.1"], &["1.21"]);
        check(&maven("(,1.0],[1.2,)"), &["0.9", "1.3"], &["1.1"]);
        check(&maven("47"), &["1"], &[]);
        check(&maven("[0.6.0-beta.2,)"), &["0.6.0"], &["0.6.0-alpha"]);
    }

    #[test]
    fn ranges_read_as_words() {
        let said = [
            (maven("[21.1.265,21.2)"), "21.1.265 or newer, below 21.2"),
            (maven("[2.0.0,3.0.0)"), "2.0.0 or newer, below 3.0.0"),
            (maven("(1.0,2.0]"), "newer than 1.0, 2.0 or older"),
            (maven("[1.21.1]"), "exactly 1.21.1"),
            (maven("(,1.0],[1.2,)"), "1.0 or older, or 1.2 or newer"),
            (maven("(,)"), "any version"),
            (fabric(">=1.21- <1.21.2-"), "1.21 or newer, below 1.21.2"),
            (fabric("~1.21.1"), "1.21.1 or newer, below 1.22"),
            (fabric("^0.5"), "0.5 or newer, below 1"),
            (fabric("1.21.x"), "1.21 or newer, below 1.22"),
            (fabric("1.21"), "exactly 1.21"),
            (quilt("1.21"), "1.21 or newer, below 2"),
            (
                read(MetadataFile::FabricModJson, &["1.21", "1.21.1"]),
                "exactly 1.21 or exactly 1.21.1",
            ),
        ];

        for (rule, words) in said {
            assert_eq!(rule.to_string(), words);
        }
    }

    #[test]
    fn says_when_something_newer_is_needed() {
        assert!(maven("[2,)").needs_newer_than("1"));
        assert!(!maven("(,1)").needs_newer_than("2"));
        assert!(fabric("~0.6").needs_newer_than("0.5.8"));
        assert!(!fabric("~0.6").needs_newer_than("0.7"));
    }
}
