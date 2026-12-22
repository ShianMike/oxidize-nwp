use super::*;
const WARN: &str = "https://opendata.dwd.de/weather/local_forecasts/warnmos/";
const SNOW: &str = "https://opendata.dwd.de/weather/nwp/snow4/";

const SNOW_PRODUCTS: List = &[
    "obdn", "obwn", "obnd", "gdn", "gwn", "obdn-6h", "obwn-6h", "obnd-6h", "obdn-12h", "obwn-12h",
    "obnd-12h", "obdn-18h", "obwn-18h", "obnd-18h", "obdn-24h", "obwn-24h", "obnd-24h",
];

pub(super) fn snow_time(q: &Query) -> Result<DateTime<Utc>> {
    let p = q.product.as_str();
    ensure!(
        p.is_empty() || SNOW_PRODUCTS.contains(&p),
        "unknown SNOW4 product"
    );
    let hours = match p {
        "gdn" | "gwn" => 6,
        _ => p
            .split_once('-')
            .map(|(_, lag)| lag.trim_end_matches('h').parse::<i64>())
            .transpose()?
            .unwrap_or(0),
    };
    q.run
        .checked_sub_signed(Duration::hours(hours))
        .context("snow interval out of range")
}

pub(super) fn models() -> Vec<Model> {
    vec![
        Model::new("warnmos","WarnMOS short-range guidance","DWD",WARN,&["grib"],resolve)
        .cycles(&[0,1,2,3,5,6,7,8,10,11,12,13,14,15,17,18,19,20,22,23]).lead(0,1)
        .note("Multiple lead times in one bzip2 GRIB2 file. Use grib --message."),
        Model::new("warnmos-long","WarnMOS extended guidance","DWD",WARN,&["grib"],resolve)
        .cycles(&[4,9,16,21]).lead(0,1).note("Extended bundle at 04, 09, 16 and 21 UTC. Use grib --message."),
        Model::new("snow4","SNOW4 snow depth, water equivalent and water supply","DWD",SNOW,
            SNOW_PRODUCTS,resolve).lead(0,1)
            .note("Six hourly grids per ZIP. Suffix selects hours before run. Daily gdn/gwn at 12 UTC contain the 06 UTC observation. Use unpack.")
    ]
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let date = q.run_id();
    let p = &q.product;
    let (url, format) = if q.model == "snow4" {
        let stamp = snow_time(q)?;
        let p = p.split('-').next().unwrap();
        let end = if p.starts_with('g') {
            stamp.format("%y%m%d")
        } else {
            stamp.format("%y%m%d%H")
        };
        (
            format!("{SNOW}{p}/sn_vzp{date}_{p}{end}.asc.zip"),
            Format::SnowZip,
        )
    } else {
        let tag = if q.model == "warnmos-long" {
            "Long"
        } else {
            ""
        };
        (
            format!("{WARN}WarnMOS{tag}{date}00.grb2.bz2"),
            Format::Bzip2,
        )
    };
    Ok(vec![Source::new("dwd", url).format(format)])
}

#[test]
fn schedule_and_snow_stamps() {
    let t = "2026-12-20T12:00:00Z".parse().unwrap();
    assert!(
        Query::new("warnmos", t, 0).resolve().unwrap()[0]
            .url
            .ends_with("WarnMOS202612201200.grb2.bz2")
    );
    assert!(Query::new("warnmos-long", t, 0).resolve().is_err());
    let snow = Query::new("snow4", t, 0);
    assert!(
        snow.resolve().unwrap()[0]
            .url
            .ends_with("_obdn26122012.asc.zip")
    );
    let past = snow
        .clone()
        .product("obwn-18h")
        .at_valid(t - Duration::hours(18))
        .unwrap();
    assert_eq!(past.run, t);
    assert!(
        past.resolve().unwrap()[0]
            .url
            .ends_with("2026122012_obwn26121918.asc.zip")
    );
    let daily = snow.product("gdn");
    assert_eq!(daily.valid_time().unwrap(), t - Duration::hours(6));
    assert!(
        daily.resolve().unwrap()[0]
            .url
            .ends_with("_gdn261220.asc.zip")
    );
    assert!(daily.at_valid(t + Duration::hours(12)).is_err());
}
