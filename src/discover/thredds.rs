//! Resolve one THREDDS inventory catalog without traversing linked catalogs.
use super::*;
use quick_xml::{
    Reader, XmlVersion,
    events::{BytesStart, Event},
};
use std::collections::HashSet;

pub(super) fn root(provider: &str) -> Option<&'static str> {
    Some(match provider {
        "metno" => crate::catalog::nordic::ROOT,
        "galicia" => crate::catalog::iberia::GAL,
        "socib" => crate::catalog::iberia::SOCIB,
        "nci" => "https://thredds.nci.org.au/thredds/",
        "gdex" => crate::catalog::gdex::ROOT,
        "nssl" => "https://data.nssl.noaa.gov/thredds/",
        "ncei" => "https://www.ncei.noaa.gov/thredds/",
        _ => return None,
    })
}

fn safe(name: &str) -> bool {
    !name.contains(['?', '#', '\\', '%', ':'])
        && !name.chars().any(char::is_control)
        && !name.split('/').any(|part| part == "." || part == "..")
        && !name.starts_with('/')
}

pub(super) fn endpoint(root: &str, prefix: &str) -> Result<Url> {
    ensure!(safe(prefix), "use a relative THREDDS catalog path");
    let mut path = prefix.to_owned();
    if !path.ends_with(".xml") {
        if !path.is_empty() && !path.ends_with('/') {
            path.push('/')
        }
        path.push_str("catalog.xml");
    }
    Ok(Url::parse(&format!("{root}catalog/{path}"))?)
}

fn attr(e: &BytesStart<'_>, name: &str) -> Result<Option<String>> {
    for a in e.attributes() {
        let a = a?;
        if a.key.local_name().as_ref() == name {
            return Ok(Some(
                a.normalized_value(XmlVersion::Implicit1_0)?.into_owned(),
            ));
        }
    }
    Ok(None)
}

pub(super) fn parse(xml: &str, url: &Url) -> Result<Listing> {
    let mut reader = Reader::from_str(xml);
    let mut catalogs = Vec::new();
    let mut files = Vec::new();
    let mut seen = HashSet::new();
    let mut http = HashSet::new();
    let mut services = Vec::new();
    let mut datasets: Vec<Option<String>> = Vec::new();
    let mut service_text = false;
    let mut catalog = false;
    let mut depth = 0usize;
    loop {
        let event = reader.read_event()?;
        let start = matches!(event, Event::Start(_));
        if start {
            depth += 1;
            ensure!(depth <= 128, "excessive THREDDS nesting");
        }
        match event {
            Event::Start(e) | Event::Empty(e) => match e.local_name().as_ref() {
                "catalog" => catalog = true,
                "service" => {
                    let name = attr(&e, "name")?.unwrap_or_default();
                    if attr(&e, "serviceType")?
                        .is_some_and(|s| s.eq_ignore_ascii_case("HTTPServer"))
                        && attr(&e, "base")?.as_deref() == Some("/thredds/fileServer/")
                    {
                        http.insert(name.clone());
                        http.extend(services.iter().cloned());
                    }
                    if start {
                        services.push(name);
                    }
                }
                "serviceName" => service_text = start,
                "catalogRef" => {
                    let Some(href) = attr(&e, "href")? else {
                        continue;
                    };
                    let local = href.strip_prefix("/thredds/catalog/").unwrap_or(&href);
                    if !safe(local) || !local.ends_with(".xml") {
                        continue;
                    }
                    let child = url.join(&href)?;
                    let Some(path) = child.path().strip_prefix("/thredds/catalog/") else {
                        continue;
                    };
                    if child.origin() != url.origin()
                        || child == *url
                        || !seen.insert(child.clone())
                    {
                        continue;
                    }
                    catalogs.push(Entry {
                        path: path.replace("%20", " "),
                        directory: true,
                        bytes: None,
                        url: child.to_string(),
                    });
                }
                "dataset" | "access" => {
                    let service =
                        attr(&e, "serviceName")?.or_else(|| datasets.last().cloned().flatten());
                    if start && e.local_name().as_ref() == "dataset" {
                        datasets.push(service.clone());
                    }
                    let Some(path) = attr(&e, "urlPath")? else {
                        continue;
                    };
                    // FMRC, NcML and OPeNDAP-only aggregations are not downloadable objects.
                    if !safe(&path) || !physical(&path) {
                        continue;
                    }
                    let child = url.join(&format!("/thredds/fileServer/{path}"))?;
                    files.push((
                        service,
                        child.clone(),
                        Entry {
                            path,
                            directory: false,
                            bytes: None,
                            url: child.to_string(),
                        },
                    ));
                }
                _ => {}
            },
            Event::Text(t) if service_text => {
                if let Some(active) = datasets.last_mut() {
                    *active = Some(t.as_ref().trim().to_owned());
                }
            }
            Event::End(e) => {
                depth = depth.checked_sub(1).context("unbalanced THREDDS catalog")?;
                match e.local_name().as_ref() {
                    "service" => {
                        services.pop();
                    }
                    "dataset" => {
                        datasets.pop();
                    }
                    "serviceName" => service_text = false,
                    _ => {}
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    ensure!(
        catalog && depth == 0,
        "invalid or incomplete THREDDS catalog"
    );
    for (service, url, entry) in files {
        if !http.is_empty() && service.is_none_or(|name| http.contains(&name)) && seen.insert(url) {
            catalogs.push(entry);
        }
    }
    Ok(Listing {
        entries: catalogs,
        continuation: None,
    })
}

fn physical(path: &str) -> bool {
    let filename = path
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    [
        ".nc",
        ".tar",
        ".nc4",
        ".cdf",
        ".h5",
        ".hdf5",
        ".grb",
        ".grib",
        ".grb2",
        ".grib2",
        ".grb1",
        ".grib1",
        ".gz",
        ".bz2",
        ".zarr.zip",
    ]
    .iter()
    .any(|ext| filename.ends_with(ext))
        || filename
            .rsplit_once(".nc_")
            .is_some_and(|(_, day)| day.len() == 8 && day.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn respects_inherited_service() {
        let url = endpoint(root("metno").unwrap(), "test").unwrap();
        let xml = r#"<catalog>
        <service name="all" serviceType="Compound">
          <service name="http" serviceType="HTTPServer" base="/thredds/fileServer/"/>
        </service>
        <dataset><metadata inherited="true"><serviceName>dapOnly</serviceName></metadata>
          <dataset urlPath="private.nc"/><dataset urlPath="public.nc" serviceName="all"/>
        </dataset>
        </catalog>"#;
        let entries = parse(xml, &url).unwrap().entries;
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].path, "public.nc");
    }
    #[test]
    fn catalogs_and_files() {
        let root = root("metno").unwrap();
        let url = endpoint(root, "model/year").unwrap();
        let body = r#"<catalog xmlns:xlink="http://www.w3.org/1999/xlink">
            <catalogRef xlink:href="month/catalog.xml"/>
            <catalogRef xlink:href="/thredds/catalog/elsewhere.xml"/>
            <catalogRef xlink:href="https://other.test/x.xml"/>
            <catalogRef xlink:href="//other.test/x.xml"/>
            <dataset urlPath="model/year/x.nc"/>
            <dataset urlPath="virtual.ncml"/>
            <dataset urlPath="unavailable.xml"/>
            <dataset urlPath="../unsafe.nc"/>
            <access urlPath="model/year/x.nc"/>
            <service serviceType="HTTPServer" base="/thredds/fileServer/"/>
        </catalog>"#;
        let entries = parse(body, &url).unwrap().entries;
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].path, "model/year/month/catalog.xml");
        assert_eq!(
            entries[1].url,
            endpoint(root, &entries[1].path).unwrap().as_str()
        );
        assert_eq!(entries[2].url, format!("{root}fileServer/model/year/x.nc"));
        assert!(!entries[2].directory);
        assert_eq!(
            parse(&body.replace("HTTPServer", "OPENDAP"), &url)
                .unwrap()
                .entries
                .len(),
            2
        );
        assert!(parse("<catalog>", &url).is_err());
        assert!(parse("<html/>", &url).is_err());
        for bad in ["../x", "//bad", "/bad", "x%2fy", "https://bad", "x?query"] {
            assert!(endpoint(root, bad).is_err());
        }
    }
}
