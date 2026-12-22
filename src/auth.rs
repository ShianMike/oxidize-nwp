//! Opt-in credentials. Keep the environment variable name, never its value.
use anyhow::{Context, Result, ensure};
use reqwest::{
    Url,
    header::{HeaderName, HeaderValue},
};
use serde::Deserialize;
use std::{env, io::Read, path::Path};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    scope: String,
    env: String,
    header: Kind,
}
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Bearer,
    Authorization,
    #[serde(rename = "x-api-key")]
    XApiKey,
    Apikey,
    #[serde(rename = "private-token")]
    PrivateToken,
}

#[derive(Debug)]
pub(crate) struct Rule {
    scope: Url,
    variable: String,
    kind: Kind,
}

pub(crate) fn https_directory(input: &str) -> Result<Url> {
    let u = Url::parse(input).context("invalid HTTPS directory")?;
    ensure!(
        u.scheme() == "https"
            && u.username().is_empty()
            && u.password().is_none()
            && u.query().is_none()
            && u.fragment().is_none()
            && u.path().ends_with('/')
            && !u.path().contains('%')
            && !input.contains('\\')
            && !input.split('/').any(|s| matches!(s, "." | "..")),
        "use an HTTPS directory ending in / without credentials, escapes, query or fragment"
    );
    Ok(u)
}

fn parse(bytes: &[u8]) -> Result<Vec<Rule>> {
    let entries: Vec<Entry> =
        serde_json::from_slice(bytes).map_err(|_| anyhow::anyhow!("invalid auth configuration"))?;
    let mut rules = vec![];
    for e in entries {
        let scope = https_directory(&e.scope)?;
        ensure!(
            !e.env.is_empty()
                && e.env
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'_'),
            "invalid credential variable name"
        );
        ensure!(
            !rules.iter().any(|r: &Rule| r.scope == scope),
            "duplicate auth scope"
        );
        rules.push(Rule {
            scope,
            variable: e.env,
            kind: e.header,
        });
    }
    rules.sort_by_key(|r| std::cmp::Reverse(r.scope.path().len()));
    Ok(rules)
}

pub(crate) fn read(path: &Path) -> Result<Vec<Rule>> {
    let mut buf = Vec::new();
    std::fs::File::open(path)
        .context("opening auth file")?
        .take(65537)
        .read_to_end(&mut buf)?;
    ensure!(buf.len() <= 65536, "auth file exceeds 64 KiB");
    parse(&buf)
}

fn matching<'a>(rules: &'a [Rule], url: &str) -> Result<Option<&'a Rule>> {
    if rules.is_empty() {
        return Ok(None);
    }
    let u = Url::parse(url)?;
    let found = rules
        .iter()
        .find(|r| r.scope.origin() == u.origin() && u.path().starts_with(r.scope.path()));
    if found.is_some() {
        ensure!(
            u.username().is_empty()
                && u.password().is_none()
                && !u.path().contains('%')
                && !url.contains('\\'),
            "ambiguous authenticated URL"
        );
    }
    Ok(found)
}

pub(crate) fn header(rules: &[Rule], url: &str) -> Result<Option<(HeaderName, HeaderValue)>> {
    let Some(rule) = matching(rules, url)? else {
        return Ok(None);
    };
    let secret = env::var(&rule.variable)
        .with_context(|| format!("set credential variable {}", rule.variable))?;
    Ok(Some(rule.header(secret)?))
}

impl Rule {
    fn header(&self, secret: String) -> Result<(HeaderName, HeaderValue)> {
        ensure!(
            !secret.trim().is_empty() && secret.trim() == secret,
            "invalid credential"
        );
        let (name, v) = match self.kind {
            Kind::Bearer => ("authorization", format!("Bearer {secret}")),
            Kind::Authorization => ("authorization", secret),
            Kind::XApiKey => ("x-api-key", secret),
            Kind::Apikey => ("apikey", secret),
            Kind::PrivateToken => ("private-token", secret),
        };
        let mut value = HeaderValue::from_str(&v).context("invalid credential header")?;
        value.set_sensitive(true);
        Ok((HeaderName::from_static(name), value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn raw_provider_headers_are_sensitive_and_strict() {
        for (kind, expected) in [
            (Kind::XApiKey, "x-api-key"),
            (Kind::Apikey, "apikey"),
            (Kind::Authorization, "authorization"),
            (Kind::PrivateToken, "private-token"),
        ] {
            let rule = Rule {
                scope: https_directory("https://example.org/").unwrap(),
                variable: "DEMO_KEY".into(),
                kind,
            };
            let (name, value) = rule.header("sample-key".into()).unwrap();
            assert_eq!(name, expected);
            assert!(value.is_sensitive());
            assert_eq!(value, "sample-key");
        }
        assert!(
            parse(br#"[{"scope":"https://example.org/","env":"KEY","header":"cookie"}]"#).is_err()
        );
        assert!(parse(br#"[{"scope":"https://example.org/","env":"KEY","header":"bearer","token":"inline"}]"#).is_err());
    }

    #[test]
    fn exact_origin_longest_scope_and_no_debug_secrets() {
        let rules = parse(
            br#"[{"scope":"https://data.test/api/","env":"FIRST","header":"authorization"},
            {"scope":"https://data.test/api/archive/","env":"SECOND","header":"bearer"}]"#,
        )
        .unwrap();
        for out in [
            "http://data.test/api/",
            "https://data.test:8443/api/",
            "https://data.test.invalid/api/",
            "https://data.test/api2/",
            "https://data.test/api/../",
        ] {
            assert!(matching(&rules, out).unwrap().is_none());
        }
        assert!(matching(&rules, "https://data.test/api/a%2fb").is_err());
        let rule = matching(&rules, "https://data.test/api/archive/data.idx")
            .unwrap()
            .unwrap();
        assert_eq!(rule.variable, "SECOND");
        let (key, value) = rule.header("example123".into()).unwrap();
        assert_eq!(key, "authorization");
        assert_eq!(value, "Bearer example123");
        assert!(value.is_sensitive() && !format!("{value:?}").contains("example123"));
        assert!(rule.header("a\r\nb".into()).is_err());
        for scope in [
            "http://example.org/",
            "https://example.org/foo",
            "https://u:p@example.org/",
            "https://example.org/?a=b",
            "https://example.org/a/../",
        ] {
            assert!(https_directory(scope).is_err());
        }
    }
}
