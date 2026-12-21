// No CLI, environment or release metadata can set these values.
pub struct Policy {
    pub identity: &'static str,
    pub issuer: &'static str,
    pub cosign_sha256: std::borrow::Cow<'static, str>,
    pub root_sha256: std::borrow::Cow<'static, str>,
    pub not_before: u64,
    pub expires: u64,
    pub version: std::borrow::Cow<'static, str>,
    pub commit: &'static str,
}

// Owner-approved F1 inputs only. The TUF metadata root and artifact.pub
// authenticate provisioning and must never replace the service trust file.
pub(crate) const COSIGN_SHA256: &str =
    "51c91de4d1a42872db0067b48518175e8cb08f6c1d53c21bdc8cb1c552f53afe";
pub(crate) const SERVICE_ROOT_SHA256: &str =
    "6494e21ea73fa7ee769f85f57d5a3e6a08725eae1e38c755fc3517c9e6bc0b66";

const PRODUCTION: Option<Policy> = None;

pub fn hex(s: &str, len: usize) -> bool {
    s.len() == len
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn literal(s: &str) -> bool {
    s.starts_with("https://")
        && s.len() > 8
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b":/._@-".contains(&b))
}

impl Policy {
    pub fn check(&self, now: u64) -> Result<(), &'static str> {
        if !literal(self.identity)
            || !literal(self.issuer)
            || !hex(&self.cosign_sha256, 64)
            || !hex(&self.root_sha256, 64)
            || !hex(self.commit, 40)
            || self.commit.bytes().all(|b| b == b'0')
            || crate::version::Version::parse(&self.version).is_none()
            || self.not_before == 0
            || !(self.not_before..self.expires).contains(&now)
        {
            return Err("invalid or expired verifier policy");
        }
        Ok(())
    }
}

fn approved_inputs(cosign: &str, service_root: &str) -> Result<(), &'static str> {
    if cosign != COSIGN_SHA256 || service_root != SERVICE_ROOT_SHA256 {
        return Err("verifier or service root differs from owner-approved F1 inputs");
    }
    Ok(())
}

pub fn production() -> Result<&'static Policy, &'static str> {
    let policy = PRODUCTION
        .as_ref()
        .ok_or("production trust disabled: exact owner-approved signer and OIDC issuer required")?;
    policy.check(now()?)?;
    approved_inputs(&policy.cosign_sha256, &policy.root_sha256)?;
    // Constrain independently supplied pins. Never derive authorization from a bundle.
    if policy.issuer != "https://token.actions.githubusercontent.com"
        || policy.identity
            != format!(
                "https://github.com/kurumilang/kurumi/.github/workflows/release.yml@refs/tags/v{}",
                policy.version
            )
    {
        return Err("unexpected production workflow or issuer");
    }
    Ok(policy)
}

pub fn now() -> Result<u64, &'static str> {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .map_err(|_| "invalid system clock")
}

#[test]
fn baseline_is_exact_and_does_not_enable_production() {
    let shell = include_str!("../bootstrap.sh");
    for (name, digest) in [
        ("cosign_sha", COSIGN_SHA256),
        ("root_sha", SERVICE_ROOT_SHA256),
    ] {
        assert!(hex(digest, 64));
        let assignments: Vec<_> = shell
            .lines()
            .filter(|l| l.starts_with(&format!("{name}=")))
            .collect();
        assert_eq!(assignments, [format!("{name}='{digest}'")]);
    }
    assert!(approved_inputs(COSIGN_SHA256, SERVICE_ROOT_SHA256).is_ok());
    let mut changed = COSIGN_SHA256.to_owned();
    changed.replace_range(..1, if changed.starts_with('0') { "1" } else { "0" });
    assert!(approved_inputs(&changed, SERVICE_ROOT_SHA256).is_err());
    assert!(approved_inputs(COSIGN_SHA256, COSIGN_SHA256).is_err());
    assert!(production().is_err());
}

#[test]
fn no_production_authority() {
    assert!(production().is_err());
    for s in [
        "",
        "*",
        "https://repo/*",
        "https://repo/?",
        "https://[ab]",
        "https://a b",
        "https://a\n",
    ] {
        assert!(!literal(s));
    }
}
