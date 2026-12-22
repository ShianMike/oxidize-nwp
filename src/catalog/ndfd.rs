//! National Digital Forecast Database. File timestamps are WMO issue minutes,
//! distinct from the reference and validity times inside each bulletin.
use super::*;
use chrono::{Datelike, NaiveDateTime};

const S3: &str = "https://noaa-ndfd-pds.s3.amazonaws.com/";
const SECTORS: &[(&str, &str)] = &[
    ("conus", "UZ98"),
    ("alaska", "RZ98"),
    ("hawaii", "SZ98"),
    ("guam", "TZ98"),
    ("puertori", "AZ98"),
    ("oceanic", "YZ98"),
    ("conus-5km", "UZ88"),
    ("alaska-6km", "RZ88"),
    ("puertori-88", "AZ88"),
    ("conus-extended", "UZ97"),
    ("conus-90d", "UZ94"),
    ("conus-30d", "UZ95"),
    ("conus-14d", "UZ96"),
    ("alaska-extended", "RZ97"),
    ("alaska-90d", "RZ94"),
    ("alaska-30d", "RZ95"),
    ("alaska-14d", "RZ96"),
    ("hawaii-extended", "SZ97"),
    ("guam-extended", "TZ97"),
    ("puertori-extended", "AZ97"),
    ("oceanic-extended", "YZ97"),
    ("conus-5km-extended", "UZ87"),
    ("conus-5km-90d", "UZ84"),
    ("conus-5km-30d", "UZ85"),
    ("conus-5km-14d", "UZ86"),
    ("alaska-6km-extended", "RZ87"),
    ("alaska-6km-90d", "RZ84"),
    ("alaska-6km-30d", "RZ85"),
    ("alaska-6km-14d", "RZ86"),
];

// WMO geographic area, period and resolution identify a family of products.
// Derive both the public variable list and request validation from one table.
const SURFACE: &str = "AZ88 AZ97 AZ98 RZ87 RZ88 RZ97 RZ98 SZ97 SZ98 TZ97 TZ98 UZ87 UZ88 UZ97 UZ98";
const DAILY: &str = "AZ97 AZ98 RZ87 RZ88 RZ97 RZ98 SZ97 SZ98 TZ97 TZ98 UZ87 UZ88 UZ97 UZ98";
const MARINE: &str =
    "AZ88 AZ97 AZ98 RZ87 RZ88 RZ97 RZ98 SZ97 SZ98 TZ97 TZ98 UZ87 UZ88 UZ97 UZ98 YZ97 YZ98";
const HEAT: &str = "AZ97 AZ98 SZ97 SZ98 TZ97 TZ98 UZ97 UZ98";
const GUST: &str = "AZ88 AZ98 RZ88 RZ98 SZ98 TZ98 UZ88 UZ97 UZ98 YZ97 YZ98";
const ALERTS: &str =
    "AZ97 AZ98 RZ87 RZ88 RZ97 RZ98 SZ97 SZ98 TZ97 TZ98 UZ87 UZ88 UZ97 UZ98 YZ97 YZ98";
const ELEMENTS: &[(&str, &str, &str, &str)] = &[
    ("wdir", "YB", "KWBN", MARINE),
    ("tmpabv90d", "ZX", "KWNC", "RZ84 RZ94 UZ84 UZ94"),
    ("tmpabv30d", "ZX", "KWNC", "RZ85 RZ95 UZ85 UZ95"),
    ("tmpabv14d", "ZX", "KWNC", "RZ86 RZ96 UZ86 UZ96"),
    ("temp", "YE", "KWBN", SURFACE),
    ("apt", "YT", "KWBN", SURFACE),
    ("cig", "YM", "KWBN", "AZ98 UZ98"),
    ("conhazo", "LM", "KWNS", "UZ88 UZ98"),
    ("critfireo", "LN", "KWNS", "UZ87 UZ88 UZ97 UZ98"),
    ("dryfireo", "LO", "KWNS", "UZ87 UZ88 UZ97 UZ98"),
    ("fret", "ZE", "KWBN", "UZ97 UZ98"),
    ("fretdep", "ZL", "KWBN", "UZ97 UZ98"),
    ("frettot", "ZZ", "KWBN", "UZ97"),
    ("iceaccum", "YZ", "KWBN", "UZ88 UZ98"),
    ("llwsdir", "ZU", "KWBN", "AZ98 UZ98"),
    ("llwshgt", "ZT", "KWBN", "AZ98 UZ98"),
    ("llwsspd", "ZV", "KWBN", "AZ98 UZ98"),
    ("maxrh", "ZQ", "KWBN", DAILY),
    ("maxt", "YG", "KWBN", DAILY),
    ("minrh", "ZR", "KWBN", DAILY),
    ("mint", "YH", "KWBN", DAILY),
    ("p24less0025", "RH", "KWNH", "UZ97"),
    ("phail", "LF", "KWNS", "UZ88 UZ98"),
    ("pop12", "YD", "KWBN", DAILY),
    ("prcpabv14d", "ZY", "KWNC", "RZ86 RZ96 UZ86 UZ96"),
    ("prcpabv30d", "ZY", "KWNC", "RZ85 RZ95 UZ85 UZ95"),
    ("prcpabv90d", "ZY", "KWNC", "RZ84 RZ94 UZ84 UZ94"),
    ("prcpblw14d", "YY", "KWNC", "RZ86 RZ96 UZ86 UZ96"),
    ("prcpblw30d", "YY", "KWNC", "RZ85 RZ95 UZ85 UZ95"),
    ("prcpblw90d", "YY", "KWNC", "RZ84 RZ94 UZ84 UZ94"),
    ("ptornado", "LE", "KWNS", "UZ88 UZ98"),
    ("ptotsvrtstm", "LK", "KWNS", "UZ87 UZ88 UZ97 UZ98"),
    ("ptotxsvrtstm", "LL", "KWNS", "UZ88 UZ98"),
    ("ptstmwinds", "LG", "KWNS", "UZ88 UZ98"),
    ("pxhail", "LI", "KWNS", "UZ88 UZ98"),
    ("pxtornado", "LH", "KWNS", "UZ88 UZ98"),
    ("pxtstmwinds", "LJ", "KWNS", "UZ88 UZ98"),
    ("qpf", "YI", "KWBN", "AZ98 RZ88 RZ98 SZ98 UZ88 UZ98"),
    ("rhm", "YR", "KWBN", SURFACE),
    ("sky", "YA", "KWBN", SURFACE),
    ("snow", "YS", "KWBN", "RZ88 RZ98 SZ98 UZ88 UZ98"),
    ("snowlevel", "YO", "KWBN", "UZ98"),
    ("td", "YF", "KWBN", SURFACE),
    ("tmpblw14d", "YX", "KWNC", "RZ86 RZ96 UZ86 UZ96"),
    ("tmpblw30d", "YX", "KWNC", "RZ85 RZ95 UZ85 UZ95"),
    ("tmpblw90d", "YX", "KWNC", "RZ84 RZ94 UZ84 UZ94"),
    ("vis", "YN", "KWBN", "AZ98 UZ98"),
    ("waveh", "YK", "KWBN", MARINE),
    ("wbgt", "ZG", "KWBN", HEAT),
    ("wgust", "YW", "KWBN", GUST),
    ("wspd", "YC", "KWBN", MARINE),
    ("wwa", "ZB", "KWBN", ALERTS),
    ("wx", "YJ", "KWBN", SURFACE),
];
static PRODUCTS: LazyLock<Vec<&str>> = LazyLock::new(|| SECTORS.iter().map(|s| s.0).collect());
static VARS: LazyLock<Vec<Vec<&str>>> = LazyLock::new(|| {
    SECTORS
        .iter()
        .map(|(_, code)| {
            let mut names = ELEMENTS
                .iter()
                .filter(|e| e.3.split_ascii_whitespace().any(|v| v == *code))
                .map(|e| e.0)
                .collect::<Vec<_>>();
            names.sort_unstable_by_key(|v| match *v {
                "temp" => 0,
                "wdir" => 1,
                _ => 2,
            });
            names
        })
        .collect()
});

pub(super) fn model_spec() -> Model {
    let mut m = Model::new(
        "ndfd",
        "National Digital Forecast Database",
        "NOAA",
        "https://vlab.noaa.gov/web/mdl/ndfd-grid-data",
        &PRODUCTS,
        resolve,
    )
    .cycles(&[])
    .lead(0,1)
    .options(&["variable"])
    .note("Use the WMO issue minute or latest. Use ndfd to list times or select a valid time. Extended products cover days 4 through 7.");
    m.cycle_minutes = 1;
    m
}
pub(super) fn variables(product: &str) -> List {
    SECTORS
        .iter()
        .position(|s| s.0 == product)
        .map_or(&[], |i| VARS[i].as_slice())
}
fn file(q: &Query) -> Result<(&'static str, String)> {
    let code = SECTORS
        .iter()
        .find(|s| s.0 == q.product)
        .context("unknown NDFD product")?
        .1;
    let names = variables(&q.product);
    let var = if q.variable.is_empty() {
        names[0]
    } else {
        &q.variable
    };
    ensure!(
        names.contains(&var),
        "unknown NDFD variable for {}, see show ndfd",
        q.product
    );
    let &(name, prefix, center, _) = ELEMENTS
        .iter()
        .find(|e| e.0 == var)
        .context("unknown NDFD variable")?;
    Ok((name, format!("{prefix}{code}_{center}_")))
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let (name, key) = file(q)?;
    let url = format!(
        "{S3}wmo/{name}/{}/{key}{}",
        q.run.format("%Y/%m/%d"),
        q.run.format("%Y%m%d%H%M")
    );
    Ok(vec![Source::new("aws", url).format(Format::Ndfd)])
}

impl crate::Client {
    // Look up actual issues. Publication times vary by product and update.
    pub(crate) async fn ndfd_issues(
        &self,
        q: &Query,
        attempts: usize,
    ) -> Result<Vec<DateTime<Utc>>> {
        let (name, key) = file(q)?;
        let monthly = name.ends_with("30d") || name.ends_with("90d");
        let mut date = q.run.date_naive();
        for _ in 0..=1 {
            let path = if monthly {
                format!("wmo/{name}/{}/", date.format("%Y/%m"))
            } else {
                format!("wmo/{name}/{}/{key}", date.format("%Y/%m/%d"))
            };
            let page = self.ndfd_files(&path).await?;
            ensure!(page.continuation.is_none(), "incomplete NDFD directory");
            let mut issues = Vec::new();
            for item in page.entries {
                if let Some(stamp) = item
                    .path
                    .rsplit('/')
                    .next()
                    .and_then(|s| s.strip_prefix(&key))
                    && stamp.len() == 12
                    && stamp.bytes().all(|b| b.is_ascii_digit())
                    && let Ok(time) = NaiveDateTime::parse_from_str(stamp, "%Y%m%d%H%M")
                    && time.and_utc() <= q.run
                    && item.path == format!("wmo/{name}/{}/{key}{stamp}", time.format("%Y/%m/%d"))
                {
                    issues.push(time.and_utc());
                }
            }
            if !issues.is_empty() {
                issues.sort_unstable_by(|a, b| b.cmp(a));
                issues.truncate(attempts);
                return Ok(issues);
            }
            if monthly {
                date = date.with_day(1).context("invalid month")?;
            }
            date = date.pred_opt().context("no previous NDFD date")?;
        }
        bail!(
            "no published NDFD {name} issue in the current or previous {} through {}",
            if monthly { "month" } else { "day" },
            q.run
        )
    }
}

#[test]
fn sector_and_element_select_a_unique_wmo_path() {
    let time = "2025-01-01T00:47:00Z".parse().unwrap();
    let q = Query::new("ndfd", time, 0);
    assert_eq!(
        q.resolve().unwrap()[0].url,
        format!("{S3}wmo/temp/2025/01/01/YEUZ98_KWBN_202501010047")
    );
    assert!(
        q.clone()
            .product("oceanic")
            .variable("temp")
            .resolve()
            .is_err()
    );
    assert!(q.clone().product("guam").variable("qpf").resolve().is_err());
    assert!(q.clone().at_valid(time).is_err());
    let mut paths = std::collections::HashSet::new();
    for p in model_spec().products {
        assert!(!variables(p).is_empty());
        for v in variables(p) {
            let s = q
                .clone()
                .product(*p)
                .variable(*v)
                .resolve()
                .unwrap()
                .pop()
                .unwrap();
            assert_eq!(s.format, Format::Ndfd);
            assert!(paths.insert(s.url));
        }
    }
    assert_eq!(paths.len(), 352);
    assert!(
        q.clone().product("alaska-6km-30d").resolve().unwrap()[0]
            .url
            .contains("/ZXRZ85_KWNC_")
    );
    assert!(
        q.variable("dryfireo").resolve().unwrap()[0]
            .url
            .contains("/LOUZ98_KWNS_")
    );
}
