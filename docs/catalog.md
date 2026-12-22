# Grid catalog

The library contains 415 grid entries and 2074 products. A grid entry may describe a region, forecast range, archive or configuration of a model. The first product in each row is the default. Click a model name for provider information.

Run `oxinwp show MODEL` for options and `oxinwp urls MODEL -r YYYYMMDDHH` for resolved sources. Times are UTC. Archived entries need a date. Lead ranges are outer limits across products and cycles. A single file can hold many forecast hours. Confirm publication with `probe` or `latest`.

Search across these products, [BUFKIT station models](sources.md#station-soundings), [station guidance](sources.md#station-guidance), the point API, ARCO-ERA5, [SEAS5 and IFS 46-day stores](sources.md#seasonal-and-subseasonal-forecasts), WeatherBench, [GeoSphere Austria](sources.md#geosphere-austria) and the [Open-Meteo public database](https://registry.opendata.aws/open-meteo/) with `oxinwp models --all TERM`. Use `om`, `om --spatial` and `history` to browse variable files, spatial files and archive directories. These lists update independently. See the [examples and coverage limits](sources.md#dynamic-grid-collections).

## ARSO

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `aladin-si` | [ALADIN Slovenia](https://meteo.arso.gov.si/uploads/meteo/help/sl/NumericniRezultatiGRIB.html) | 00 06 12 18 | 0–72 / 1 h | `surface` |
| `inca-si` | [INCA Slovenia nowcasts](https://meteo.arso.gov.si/uploads/meteo/help/sl/NumericniRezultatiGRIB.html) | Every 30 min | 0 | `hourly`, `30min` |

## Bureau of Meteorology

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `access-ad` | [ACCESS-C Adelaide](https://thredds.nci.org.au/thredds/catalog/catalogs/wr45/ops_aps3/ops_aps3.html) (archive) | Hourly | 0 | `forecast`, `analysis`, `analysis-pl`, `analysis-ml`, `forecast-10min`, `forecast-10min-ml` |
| `access-bn` | [ACCESS-C Brisbane](https://thredds.nci.org.au/thredds/catalog/catalogs/wr45/ops_aps3/ops_aps3.html) (archive) | Hourly | 0 | `forecast`, `analysis`, `analysis-pl`, `analysis-ml`, `forecast-10min`, `forecast-10min-ml` |
| `access-bne` | [ACCESS-CE Brisbane ensemble](https://thredds.nci.org.au/thredds/catalog/catalogs/wr45/ops_aps3/ops_aps3.html) (archive) | 00 06 12 18 | 0 | `control`, `perturbed`, `control-10min`, `perturbed-10min` |
| `access-dn` | [ACCESS-C Darwin](https://thredds.nci.org.au/thredds/catalog/catalogs/wr45/ops_aps3/ops_aps3.html) (archive) | Hourly | 0 | `forecast`, `analysis`, `analysis-pl`, `analysis-ml`, `forecast-10min`, `forecast-10min-ml` |
| `access-g` | [ACCESS-G global](https://thredds.nci.org.au/thredds/catalog/catalogs/wr45/ops_aps3/ops_aps3.html) (archive) | 00 06 12 18 | 0 | `forecast`, `analysis`, `analysis-pl`, `analysis-ml` |
| `access-g-4003` | [ACCESS-G global archive 4003](https://thredds.nci.org.au/thredds/catalog/catalogs/wr45/ops_aps3/ops_aps3.html) (archive) | 00 06 12 18 | 0 | `forecast`, `analysis`, `analysis-pl`, `analysis-ml` |
| `access-ge` | [ACCESS-GE global ensemble](https://thredds.nci.org.au/thredds/catalog/catalogs/wr45/ops_aps3/ops_aps3.html) (archive) | 00 06 12 18 | 0 | `control`, `perturbed` |
| `access-nq` | [ACCESS-C North Queensland](https://thredds.nci.org.au/thredds/catalog/catalogs/wr45/ops_aps3/ops_aps3.html) (archive) | Hourly | 0 | `forecast`, `analysis`, `analysis-pl`, `analysis-ml`, `forecast-10min`, `forecast-10min-ml` |
| `access-nqe` | [ACCESS-CE North Queensland ensemble](https://thredds.nci.org.au/thredds/catalog/catalogs/wr45/ops_aps3/ops_aps3.html) (archive) | 00 06 12 18 | 0 | `control`, `perturbed`, `control-10min`, `perturbed-10min` |
| `access-ph` | [ACCESS-C Perth](https://thredds.nci.org.au/thredds/catalog/catalogs/wr45/ops_aps3/ops_aps3.html) (archive) | Hourly | 0 | `forecast`, `analysis`, `analysis-pl`, `analysis-ml`, `forecast-10min`, `forecast-10min-ml` |
| `access-phe` | [ACCESS-CE Perth ensemble](https://thredds.nci.org.au/thredds/catalog/catalogs/wr45/ops_aps3/ops_aps3.html) (archive) | 00 06 12 18 | 0 | `control`, `perturbed`, `control-10min`, `perturbed-10min` |
| `access-s2` | [ACCESS-S2 atmospheric hindcasts](https://thredds.nci.org.au/thredds/catalog/catalogs/ux62/access-s2/access-s2.html) (archive) | 00 | 0 | `monthly`, `daily`, `hourly` |
| `access-s2-calibrated` | [ACCESS-S2 calibrated hindcasts over Australia](https://thredds.nci.org.au/thredds/catalog/catalogs/ux62/access-s2/access-s2.html) (archive) | 00 | 0 | `monthly`, `daily` |
| `access-s2-ice` | [ACCESS-S2 sea ice hindcasts](https://thredds.nci.org.au/thredds/catalog/catalogs/ux62/access-s2/access-s2.html) (archive) | 00 | 0 | `monthly`, `daily` |
| `access-s2-ocean` | [ACCESS-S2 ocean hindcasts](https://thredds.nci.org.au/thredds/catalog/catalogs/ux62/access-s2/access-s2.html) (archive) | 00 | 0 | `monthly`, `daily` |
| `access-sy` | [ACCESS-C Sydney](https://thredds.nci.org.au/thredds/catalog/catalogs/wr45/ops_aps3/ops_aps3.html) (archive) | Hourly | 0 | `forecast`, `analysis`, `analysis-pl`, `analysis-ml`, `forecast-10min`, `forecast-10min-ml` |
| `access-sye` | [ACCESS-CE Sydney ensemble](https://thredds.nci.org.au/thredds/catalog/catalogs/wr45/ops_aps3/ops_aps3.html) (archive) | 00 06 12 18 | 0 | `control`, `perturbed`, `control-10min`, `perturbed-10min` |
| `access-vt` | [ACCESS-C Victoria and Tasmania](https://thredds.nci.org.au/thredds/catalog/catalogs/wr45/ops_aps3/ops_aps3.html) (archive) | Hourly | 0 | `forecast`, `analysis`, `analysis-pl`, `analysis-ml`, `forecast-10min`, `forecast-10min-ml` |
| `access-vte` | [ACCESS-CE Victoria and Tasmania ensemble](https://thredds.nci.org.au/thredds/catalog/catalogs/wr45/ops_aps3/ops_aps3.html) (archive) | 00 06 12 18 | 0 | `control`, `perturbed`, `control-10min`, `perturbed-10min` |
| `auswave-g` | [AUSWAVE regional grids and spectra](https://thredds.nci.org.au/thredds/catalog/rr6/waves/catalog.html) (archive) | 00 12 | 0 | `AIS.grid`, `AUSA.grid`, `FJ01.grid`, `AIS.spec`, `AUBR.spec`, `AUBY.spec`, `AUG4.spec`, `AUNW.spec`, `AUQD.spec`, `AUSA.nest`, `FJ01.spec`, `POM1.spec`, `WAXA.spec` |
| `auswave-nat` | [AUSWAVE national mesh and spectra](https://thredds.nci.org.au/thredds/catalog/rr6/waves/catalog.html) (archive) | 00 12 | 0 | `NAT.msh`, `NAT.spec` |
| `barra-ad` | [BARRA-AD Adelaide 1.5 km](https://registry.opendata.aws/australian-bureau-of-meteorology-barra-1/) (archive) | 00 06 12 18 | 0 | `spec`, `slv`, `prs`, `static` |
| `barra-c2` | [BARRA-C2 Australian convection-permitting reanalysis](https://registry.opendata.aws/australian-bureau-of-meteorology-barra-2/) (archive) | 00 | 0 | `1hr`, `20min`, `3hr`, `day`, `mon`, `fx` |
| `barra-ph` | [BARRA-PH Perth 1.5 km](https://registry.opendata.aws/australian-bureau-of-meteorology-barra-1/) (archive) | 00 06 12 18 | 0 | `spec`, `slv`, `prs`, `static` |
| `barra-r` | [BARRA-R Australasian regional reanalysis](https://registry.opendata.aws/australian-bureau-of-meteorology-barra-1/) (archive) | 00 06 12 18 | 0 | `spec`, `slv`, `prs`, `mdl`, `cld`, `an-spec`, `an-slv`, `an-prs`, `an-mdl`, `an-cld`, `static` |
| `barra-r2` | [BARRA-R2 Australasian regional reanalysis](https://registry.opendata.aws/australian-bureau-of-meteorology-barra-2/) (archive) | 00 | 0 | `1hr`, `3hr`, `day`, `mon`, `fx` |
| `barra-r2-convective` | [BARRA-R2 Australian convective diagnostics](https://registry.opendata.aws/australian-bureau-of-meteorology-barra-2/) (archive) | 00 | 0 | `1hr`, `day`, `mon`, `fx` |
| `barra-re2` | [BARRA-RE2 ensemble reanalysis](https://registry.opendata.aws/australian-bureau-of-meteorology-barra-2/) (archive) | 00 | 0 | `1hr`, `3hr`, `day`, `mon`, `fx` |
| `barra-re2-convective` | [BARRA-RE2 Australian convective diagnostics](https://registry.opendata.aws/australian-bureau-of-meteorology-barra-2/) (archive) | 00 | 0 | `3hr` |
| `barra-sy` | [BARRA-SY Sydney 1.5 km](https://registry.opendata.aws/australian-bureau-of-meteorology-barra-1/) (archive) | 00 06 12 18 | 0 | `spec`, `slv`, `prs`, `static` |
| `barra-ta` | [BARRA-TA Tasmania 1.5 km](https://registry.opendata.aws/australian-bureau-of-meteorology-barra-1/) (archive) | 00 06 12 18 | 0 | `spec`, `slv`, `prs`, `static` |

## CHMI

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `aladin` | [ALADIN Central Europe 2.3 km](https://opendata.chmi.cz/meteorology/weather/nwp_aladin/) | 00 06 12 18 | 0 | `surface`, `pressure` |
| `aladin-cz` | [ALADIN Czechia 1 km](https://opendata.chmi.cz/meteorology/weather/nwp_aladin/) | 00 06 12 18 | 0 | `surface` |

## CMA

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `cma-dust` | [CMA 15 km Asian dust forecast](https://registry.opendata.aws/wis2-global-cache/) | 00 12 | 0–168 / 1 h | `asia` |
| `cma-geps` | [CMA global ensemble guidance](https://registry.opendata.aws/wis2-global-cache/) | 00 12 | 0–360 / 3 h | `global` |

## CPTEC/INPE

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `bam` | [Brazilian Atmospheric Model](https://dataserver.cptec.inpe.br/dataserver_modelos) | 00 | 0–264 / 6 h | `TQ0666L064` |
| `besm` | [Brazilian Earth System Model ocean](https://dataserver.cptec.inpe.br/dataserver_modelos) | 00 | 0 | `besm_tos`, `ice`, `ocean_month`, `ocean_static`, `srflx`, `tempsalt`, `ucur`, `vcur` |
| `besm-atmos` | [Brazilian Earth System Model atmosphere](https://dataserver.cptec.inpe.br/dataserver_modelos) | 00 | 6–9528 / 6 h | `GPOSETA`, `GPOSNMC` |
| `brams` | [BRAMS South America 8 km](https://dataserver.cptec.inpe.br/dataserver_modelos) | 00 | 0–192 / 1 h | `ams_08km` |
| `brams-15` | [BRAMS South America 15 km](https://dataserver.cptec.inpe.br/dataserver_modelos) | 00 | 0–72 / 3 h | `previsao` |
| `brams-gases` | [BRAMS atmospheric gases 15 km](https://dataserver.cptec.inpe.br/dataserver_modelos) (archive) | 00 | 0–24 / 3 h | `gases` |
| `cptec-soil` | [Global soil moisture](https://dataserver.cptec.inpe.br/dataserver_modelos) | 00 12 | 0 | `GPNR` |
| `eta` | [Eta South America](https://dataserver.cptec.inpe.br/dataserver_modelos) | 00 | 0–264 / 1 h | `ams_08km`, `ams_40km`, `ons_40km` |
| `eta-rjsp` | [Eta Rio de Janeiro and São Paulo 1 km](https://dataserver.cptec.inpe.br/dataserver_modelos) (archive) | 00 | 0–72 / 1 h | `rjsp_01km` |
| `merge-era` | [MERGE-ERA daily precipitation](https://dataserver.cptec.inpe.br/dataserver_modelos) (archive) | 00 | 0 | `daily` |
| `monan` | [MONAN global 10 km](https://dataserver.cptec.inpe.br/dataserver_modelos) | 00 12 | 0–264 / 3 h | `10km` |
| `smna` | [CPTEC SMNA global archive](https://dataserver.cptec.inpe.br/dataserver_modelos) (archive) | 00 | 0–264 / 6 h | `TQ0299L064` |
| `wrf-cptec` | [WRF South America 7 km](https://dataserver.cptec.inpe.br/dataserver_modelos) | 00 | 0–180 / 1 h | `ams_07km` |
| `ww3-cptec` | [WAVEWATCH III global 0.25°](https://dataserver.cptec.inpe.br/dataserver_modelos) | 00 | 0–120 / 3 h | `gl_0p25` |

## Cyprus Department of Meteorology

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `wrf-cyprus` | [Cyprus WRF](https://registry.opendata.aws/wis2-global-cache/) | 00 12 | 0 | `T2m`, `W10m`, `MSLP`, `Precipitation` |

## DMI

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `dkss` | [DMI storm surge](https://www.dmi.dk/friedata/dokumentation/forecast-data) | 00 06 12 18 | 0–120 / 1 h | `NSBS`, `IDW`, `IF`, `LB`, `LF`, `WS` |
| `dmi-wam` | [DMI wave forecast](https://www.dmi.dk/friedata/dokumentation/forecast-data) | 00 06 12 18 | 0–132 / 1 h | `NSB`, `DW`, `NATLANT` |
| `harmonie-dini` | [HARMONIE Northwestern Europe 2 km](https://www.dmi.dk/friedata/dokumentation/forecast-data) | 00 03 06 09 12 15 18 21 | 0–60 / 1 h | `SF`, `PL`, `ML` |
| `harmonie-dini-eps` | [HARMONIE Northwestern Europe ensemble statistics](https://www.dmi.dk/friedata/dokumentation/forecast-data) | Hourly | 0–54 / 1 h | `MEANS`, `PERCENTILES`, `PROBABILITIES` |
| `harmonie-ig` | [HARMONIE Iceland and Greenland 2 km](https://www.dmi.dk/friedata/dokumentation/forecast-data) | 00 03 06 09 12 15 18 21 | 0–72 / 1 h | `SF`, `PL`, `ML` |

## DWD

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `aicon` | [AI-based ICON](https://opendata.dwd.de/weather/nwp/v1/m) | 00 06 12 18 | 0–120 / 1 h | `grib2` |
| `cosmo-r6g2` | [COSMO-R6G2 regional reanalysis](https://opendata.dwd.de/climate_environment/REA/) (archive) | 00 | 0 | `monthly`, `daily`, `hourly`, `hourly-mean`, `hourly-z`, `daily-z`, `monthly-z` |
| `cosmo-rea6` | [COSMO-REA6 regional reanalysis](https://opendata.dwd.de/climate_environment/REA/) (archive) | 00 | 0 | `monthly`, `daily`, `hourly`, `monthly-3d`, `daily-3d`, `hourly-3d` |
| `cwam` | [Coastal Wave Model North Sea and Baltic Sea](https://opendata.dwd.de/weather/maritime/wave_models) | 00 12 | 0–78 / 1 h | `swh`, `mwd`, `tm10`, `dd_10m`, `sp_10m`, `shts`, `mdts`, `mpts`, `ppts`, `shww`, `mdww`, `mpww`, `ppww` |
| `ewam` | [European Wave Model](https://opendata.dwd.de/weather/maritime/wave_models) | 00 12 | 0–78 / 1 h | `swh`, `mwd`, `tm10`, `dd_10m`, `sp_10m`, `shts`, `mdts`, `mpts`, `ppts`, `shww`, `mdww`, `mpww`, `ppww` |
| `gwam` | [Global Wave Model](https://opendata.dwd.de/weather/maritime/wave_models) | 00 12 | 0–174 / 3 h | `swh`, `mwd`, `tm10`, `dd_10m`, `sp_10m`, `shts`, `mdts`, `mpts`, `ppts`, `shww`, `mdww`, `mpww`, `ppww` |
| `icon` | [ICON Global](https://opendata.dwd.de/weather/nwp/v1/m) | 00 06 12 18 | 0–180 / 1 h | `grib2` |
| `icon-art` | [ICON Aerosols](https://opendata.dwd.de/weather/nwp/v1/m) | 00 06 12 18 | 0–120 / 1 h | `grib2` |
| `icon-art-eps` | [ICON Aerosol Ensemble](https://opendata.dwd.de/weather/nwp/v1/m) | 00 06 12 18 | 0–120 / 1 h | `grib2` |
| `icon-art-eu` | [ICON Europe Aerosols](https://opendata.dwd.de/weather/nwp/v1/m) | 00 06 12 18 | 0–120 / 1 h | `grib2` |
| `icon-art-eu-eps` | [ICON Europe Aerosol Ensemble](https://opendata.dwd.de/weather/nwp/v1/m) | 00 06 12 18 | 0–120 / 1 h | `grib2` |
| `icon-d2` | [ICON Germany](https://opendata.dwd.de/weather/nwp/v1/m) | 00 03 06 09 12 15 18 21 | 0–48 / 1 h | `grib2` |
| `icon-d2-eps` | [ICON Germany Ensemble](https://opendata.dwd.de/weather/nwp/v1/m) | 00 03 06 09 12 15 18 21 | 0–48 / 1 h | `grib2` |
| `icon-d2-ruc` | [ICON Germany Rapid Update](https://opendata.dwd.de/weather/nwp/v1/m) | Hourly | 0–14 / 1 h | `grib2` |
| `icon-d2-ruc-eps` | [ICON Germany Rapid Update Ensemble](https://opendata.dwd.de/weather/nwp/v1/m) | Hourly | 0–14 / 1 h | `grib2` |
| `icon-dream-eu` | [ICON-DREAM European reanalysis](https://opendata.dwd.de/climate_environment/REA/) (archive) | 00 | 0 | `monthly`, `daily`, `hourly`, `constant`, `grid` |
| `icon-dream-global` | [ICON-DREAM global reanalysis](https://opendata.dwd.de/climate_environment/REA/) (archive) | 00 | 0 | `monthly`, `daily`, `hourly`, `constant`, `grid` |
| `icon-eps` | [ICON Global Ensemble](https://opendata.dwd.de/weather/nwp/v1/m) | 00 06 12 18 | 0–180 / 1 h | `grib2` |
| `icon-eu` | [ICON Europe](https://opendata.dwd.de/weather/nwp/v1/m) | 00 03 06 09 12 15 18 21 | 0–120 / 1 h | `grib2` |
| `icon-eu-eps` | [ICON Europe Ensemble](https://opendata.dwd.de/weather/nwp/v1/m) | 00 06 12 18 | 0–120 / 1 h | `grib2` |
| `snow4` | [SNOW4 snow depth, water equivalent and water supply](https://opendata.dwd.de/weather/nwp/snow4/) | 00 06 12 18 | 0 | `obdn`, `obwn`, `obnd`, `gdn`, `gwn`, `obdn-6h`, `obwn-6h`, `obnd-6h`, `obdn-12h`, `obwn-12h`, `obnd-12h`, `obdn-18h`, `obwn-18h`, `obnd-18h`, `obdn-24h`, `obwn-24h`, `obnd-24h` |
| `warnmos` | [WarnMOS short-range guidance](https://opendata.dwd.de/weather/local_forecasts/warnmos/) | 00 01 02 03 05 06 07 08 10 11 12 13 14 15 17 18 19 20 22 23 | 0 | `grib` |
| `warnmos-long` | [WarnMOS extended guidance](https://opendata.dwd.de/weather/local_forecasts/warnmos/) | 04 09 16 21 | 0 | `grib` |

## ECCC

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `cansips` | [Canadian Seasonal to Interannual Prediction System](https://eccc-msc.github.io/open-data/msc-data/nwp_cansips/readme_cansips-datamart_en/) | 00 | 0 | `P00M`, `P01M`, `P02M`, `P03M`, `P04M`, `P05M`, `P06M`, `P07M`, `P08M`, `P09M`, `P10M`, `P11M`, `P00M-P02M`, `P01M-P03M`, `P02M-P04M`, `P03M-P05M`, `P04M-P06M`, `P05M-P07M`, `P06M-P08M`, `P07M-P09M`, `P08M-P10M`, `P09M-P11M` |
| `cansips-hindcast` | [Canadian Seasonal to Interannual Prediction System hindcasts](https://eccc-msc.github.io/open-data/msc-data/nwp_cansips/readme_cansips-datamart_en/) (archive) | 00 | 0 | `P00M`, `P01M`, `P02M`, `P03M`, `P04M`, `P05M`, `P06M`, `P07M`, `P08M`, `P09M`, `P10M`, `P11M` |
| `caps` | [Canadian Arctic Prediction](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | 00 12 | 0–48 / 1 h | `grib2` |
| `ciops` | [Coastal Ice Ocean East](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | 00 06 12 18 | 0–48 / 1 h | `netcdf` |
| `gdps` | [Global Deterministic](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | 00 12 | 0–240 / 1 h | `grib2` |
| `gdps-geml` | [Global GEML](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | 00 12 | 0–240 / 6 h | `grib2` |
| `gdsps` | [Global Storm Surge](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | 00 12 | 0–240 / 1 h | `netcdf` |
| `gdwps` | [Global Deterministic Wave](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | 00 12 | 0–240 / 1 h | `grib2` |
| `geps` | [Global Ensemble](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | 00 12 | 0–384 / 3 h | `grib2` |
| `geps-prob` | [Global Ensemble probabilities](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | 00 12 | 3–384 / 3 h | `grib2` |
| `gewps` | [Global Ensemble Wave](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | 00 12 | 0–384 / 3 h | `grib2` |
| `giops` | [Global Ice Ocean](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | 00 12 | 0–240 / 3 h | `netcdf` |
| `hrdlps` | [High Resolution Land](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | 00 12 | 0–48 / 1 h | `netcdf` |
| `hrdpa` | [High Resolution Precipitation Analysis](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | 00 06 12 18 | 0 | `grib2` |
| `hrdps` | [High Resolution Deterministic](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | 00 06 12 18 | 0–48 / 1 h | `grib2` |
| `hrepa` | [High Resolution Ensemble Precipitation Analysis](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | 00 06 12 18 | 0 | `netcdf` |
| `nsrps-caldas` | [Canadian Land Data Assimilation System](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | 00 03 06 09 12 15 18 21 | 0 | `netcdf` |
| `ohps` | [Operational Hydrodynamic Prediction System, St. Lawrence](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | Hourly | 0–48 / 1 h | `netcdf` |
| `raqdps` | [Regional Air Quality](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | 00 12 | 0–72 / 1 h | `grib2` |
| `rdaqa` | [Regional Air Quality Analysis](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | Hourly | 0 | `grib2` |
| `rdpa` | [Regional Precipitation Analysis](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | 00 06 12 18 | 0 | `grib2` |
| `rdps` | [Regional Deterministic](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | 00 06 12 18 | 0–84 / 1 h | `grib2` |
| `rdwps` | [Lake Erie Deterministic Wave](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | 00 06 12 18 | 0–84 / 1 h | `grib2` |
| `reps` | [Regional Ensemble](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | 00 06 12 18 | 0–72 / 3 h | `grib2` |
| `resps` | [Northwest Atlantic Ensemble Storm Surge](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | 00 12 | 0–72 / 1 h | `netcdf` |
| `rewps` | [Great Lakes Ensemble Wave](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | 00 06 12 18 | 0–72 / 3 h | `grib2` |
| `riops` | [Regional Ice Ocean](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | 00 06 12 18 | 0–48 / 1 h | `netcdf` |
| `wcps` | [Water Cycle Prediction](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) | 00 06 12 18 | 0–48 / 1 h | `netcdf` |

## ECMWF

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `aifs` | [AI Forecasting System Single](https://www.ecmwf.int/en/forecasts/datasets/open-data) | 00 06 12 18 | 0–360 / 6 h | `oper`, `wave` |
| `aifs-ens` | [AI Forecasting System Ensemble](https://www.ecmwf.int/en/forecasts/datasets/open-data) | 00 06 12 18 | 0–360 / 6 h | `enfo-cf`, `enfo-pf`, `waef-cf`, `waef-pf`, `enfo-ep`, `waef-ep` |
| `ifs` | [Integrated Forecasting System 0.25°](https://www.ecmwf.int/en/forecasts/datasets/open-data) | 00 06 12 18 | 0–360 / 3 h | `oper`, `wave`, `enfo`, `waef`, `enfo-ep`, `waef-ep` |
| `ifs-01` | [Integrated Forecasting System 0.1°](https://www.ecmwf.int/en/forecasts/datasets/open-data) | 00 06 12 18 | 0–360 / 3 h | `oper-sfc`, `oper-pl`, `wave-sfc`, `enfo-sfc`, `enfo-pl`, `waef-sfc`, `enfo-ep-sfc`, `enfo-ep-pl`, `waef-ep-sfc` |
| `ifs-04` | [Integrated Forecasting System 0.4 degree archive](https://www.ecmwf.int/en/forecasts/datasets/open-data) (archive) | 00 06 12 18 | 0–360 / 3 h | `oper`, `wave`, `enfo`, `waef`, `enfo-ep`, `waef-ep` |
| `mmsf` | [IFS seasonal multi-model stream, monthly forecast](https://confluence.ecmwf.int/pages/viewpage.action?pageId=663003981) | 00 | 0 | `1m`, `2m`, `3m`, `4m`, `5m`, `6m`, `7m` |

## FMI

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `fmi-harmonie` | [HARMONIE Scandinavia surface](https://en.ilmatieteenlaitos.fi/open-data-manual-forecast-models) | 00 03 06 09 12 15 18 21 | 0–66 / 1 h | `grib2`, `netcdf` |
| `fmi-nemo` | [NEMO Baltic Sea surface](https://en.ilmatieteenlaitos.fi/open-data-manual-forecast-models) | 00 12 | 0–120 / 1 h | `grib2`, `netcdf` |
| `fmi-wam` | [WAM Baltic Sea waves](https://en.ilmatieteenlaitos.fi/open-data-manual-forecast-models) | 00 06 12 18 | 6–66 / 1 h | `grib2`, `netcdf` |
| `hirlam` | [HIRLAM 7.4](https://registry.opendata.aws/hirlam/) (archive) | 00 06 12 18 | 0 | `surface`, `pressure` |
| `silam` | [SILAM global atmospheric composition](https://registry.opendata.aws/silam/) | 00 | 0–96 / 24 h | `global` |

## HungaroMet

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `arome-hu` | [AROME Hungary](https://odp.met.hu/weather/nwp/) | 00 06 12 18 | 0–48 / 1 h | `T2`, `CCL`, `Cape`, `CloudTot`, `DT`, `Geopot_p1000`, `Geopot_p500`, `Geopot_p700`, `Geopot_p850`, `InstPrec`, `PSurf`, `PrecTot`, `RelHum2`, `RelHum_p1000`, `RelHum_p500`, `RelHum_p700`, `RelHum_p850`, `RelHum_pbl_h100`, `SWRadSurf`, `SnowM`, `SnowTot`, `Snowd`, `SurfRain`, `T_p1000`, `T_p500`, `T_p700`, `T_p850`, `T_pbl_h100`, `Tmax2`, `Tmin2`, `Tsurf`, `U10`, `V10`, `Wgust`, `lsmask`, `mslpres`, `pblh`, `surfgeo`, `u_p1000`, `u_p500`, `u_p700`, `u_p850`, `u_pbl_h100`, `v_p1000`, `v_p500`, `v_p700`, `v_p850`, `v_pbl_h100` |
| `chimere-hu` | [CHIMERE Hungary air quality](https://odp.met.hu/weather/nwp/) | 00 | 0–48 / 1 h | `NO2`, `O3`, `PM10`, `PM25`, `SO2` |
| `focus-hu` | [FOCUS Hungary](https://odp.met.hu/weather/nwp/) | 00 | 0–168 / 1 h | `T2`, `CL`, `CL12h`, `CL24h`, `CL6h`, `GFE_CsapVE`, `GFE_CsapVF`, `GFE_CsapVH`, `GFE_CsapVHe`, `GFE_CsapVO`, `LSM`, `OROG`, `Prec`, `Prec12h`, `Prec24h`, `Prec6h`, `PrecProb`, `PrecProb20`, `PrecProb5`, `Pres`, `RHU2`, `RadGlobal`, `Snowdrift`, `Snowdrift12h`, `Snowdrift24h`, `Snowdrift6h`, `TMax2`, `TMin2`, `Tmax6h`, `Tmin6h`, `WDir10`, `WDir12h`, `WDir24h`, `WDir6h`, `WGust`, `WGust12h`, `WGust24h`, `WGust6h`, `WGustMin24h`, `WSpeed10`, `WSpeed12h`, `WSpeed24h`, `WSpeed6h`, `WSpeedMax24h`, `WSpeedMin24h`, `newCloudyWT`, `newCloudyWT12h`, `newCloudyWT24h`, `newCloudyWT6h`, `newPtypeWT`, `newPtypeWT12h`, `newPtypeWT24h`, `newPtypeWT6h`, `weather`, `weather12h`, `weather24h`, `weather6h` |
| `meander` | [MEANDER Hungary nowcasts](https://odp.met.hu/weather/nwp/) | Hourly | 0–2 / 1 h | `T2`, `PSEALEVEL`, `PSFC`, `U10`, `V10`, `Visibility`, `WGUST`, `cloudines`, `maxRadSig`, `presWeather`, `simpleWeather`, `sumPrec_01hour`, `sumRadPrec` |
| `wrf-hu` | [WRF Hungary](https://odp.met.hu/weather/nwp/) | 00 06 12 18 | 0–36 / 1 h | `T2`, `CLOUD_BASE`, `CLOUD_HIGH`, `CLOUD_LOW`, `CLOUD_MID`, `CLOUD_TOTAL`, `Geopot_p1000`, `Geopot_p500`, `Geopot_p700`, `Geopot_p850`, `PBLH`, `PSEALVLC`, `RAIN_TOT`, `RelHum_p1000`, `RelHum_p500`, `RelHum_p700`, `RelHum_p850`, `SNOWH`, `SWDOWN`, `T_p1000`, `T_p500`, `T_p700`, `T_p850`, `T_pbl_h100`, `U10`, `V10`, `WGUST`, `maxLogz`, `u_p1000`, `u_p500`, `u_p700`, `u_p850`, `v_p1000`, `v_p500`, `v_p700`, `v_p850` |

## IMGW-PIB

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `alaro-pl` | [ALARO Poland](https://danepubliczne.imgw.pl/pl/datastore?product=ALARO_pub) | 00 06 12 18 | 0–99 / 3 h | `grid` |
| `arome-pl` | [AROME Poland](https://danepubliczne.imgw.pl/pl/datastore?product=AROME_pub) | 00 06 12 18 | 0–42 / 1 h | `grid` |
| `cosmo-pl` | [COSMO 2k8 Poland](https://danepubliczne.imgw.pl/pl/datastore?product=COSMO%20HVD%2000%2F00) | 00 06 12 18 | 0–60 / 1 h | `00`, `01`, `00c`, `01c` |

## ItaliaMeteo

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `icon-2i` | [ICON-2I Italy](https://meteohub.agenziaitaliameteo.it/ui/user-guide?lang=en) | 00 12 | 0 | `surface`, `pressure`, `soil` |
| `icon-2i-ruc` | [ICON-2I Italy rapid update](https://meteohub.agenziaitaliameteo.it/ui/user-guide?lang=en) | 00 03 06 09 12 15 18 21 | 0 | `surface`, `pressure`, `soil` |
| `italy-seasonal` | [Seasonal downscaling over Italy](https://meteohub.agenziaitaliameteo.it/ui/user-guide?lang=en) (archive) | 00 | 0 | `m0`, `m1`, `m2`, `m3`, `m4`, `m5` |
| `italy-subseasonal` | [Subseasonal weekly forecasts over Italy](https://meteohub.agenziaitaliameteo.it/ui/user-guide?lang=en) | 00 | 0 | `w1`, `w2`, `w3`, `w4` |
| `moloch-aim` | [MOLOCH AIM](https://meteohub.agenziaitaliameteo.it/ui/user-guide?lang=en) | 00 12 | 0 | `surface`, `pressure` |
| `shyfem` | [SHYFEM hydrodynamic forecasts](https://meteohub.agenziaitaliameteo.it/ui/user-guide?lang=en) | 00 | 0 | `ICON-assim`, `ICON-noassim`, `ECMWF-assim`, `ECMWF-noassim`, `BOLAM-assim`, `BOLAM-noassim` |
| `wrf-italy` | [WRF Italy](https://meteohub.agenziaitaliameteo.it/ui/user-guide?lang=en) | 00 12 | 0 | `surface`, `pressure` |
| `ww3-medita` | [WAVEWATCH III Mediterranean](https://meteohub.agenziaitaliameteo.it/ui/user-guide?lang=en) | 00 | 0 | `wave` |

## JMA

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `cwm` | [Coastal Wave Model Japan](https://database.rish.kyoto-u.ac.jp/arch/jmadata/data/gpv/original) | 00 06 12 18 | 0 | `wave`, `Pcws` |
| `gsm` | [Global Spectral Model](https://database.rish.kyoto-u.ac.jp/arch/jmadata/data/gpv/original) | 00 06 12 18 | 0–264 / 1 h | `global`, `surface`, `pressure` |
| `gwm` | [Global Wave Model](https://database.rish.kyoto-u.ac.jp/arch/jmadata/data/gpv/original) | 00 06 12 18 | 0–264 / 1 h | `wave`, `Pcws`, `Pwcmp` |
| `msm` | [Mesoscale Model Japan](https://database.rish.kyoto-u.ac.jp/arch/jmadata/data/gpv/original) | 00 03 06 09 12 15 18 21 | 0–78 / 1 h | `surface`, `pressure` |
| `msm-daily` | [Mesoscale Model daily grids](https://database.rish.kyoto-u.ac.jp/arch/jmadata/data/gpv/netcdf/) | 00 | 0 | `surface`, `pressure`, `r1h` |
| `msm-nc` | [Mesoscale Model Japan recent forecasts](https://database.rish.kyoto-u.ac.jp/arch/jmadata/data/gpv/latest/) | 00 03 06 09 12 15 18 21 | 0 | `surface`, `pressure` |
| `rsm-daily` | [Regional Spectral Model daily grids](https://database.rish.kyoto-u.ac.jp/arch/jmadata/data/gpv/netcdf/) (archive) | 00 | 0 | `surface`, `pressure`, `r1h` |

## MET Norway

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `aice-v2` | [MET Arctic sea ice v2](https://thredds.met.no/thredds/catalog/metno.html) | 12 | 0 | `ice` |
| `arome-arctic` | [AROME Arctic](https://thredds.met.no/thredds) | 00 03 06 09 12 15 18 21 | 0 | `det`, `det_vc`, `lagged_6_h_tracking` |
| `arome-arctic-member` | [AROME Arctic individual members](https://thredds.met.no/thredds/catalog/metno.html) | Hourly | 0–66 / 1 h | `sfc`, `pl`, `ml`, `hl` |
| `arome-metcoop` | [AROME MetCoOp](https://thredds.met.no/thredds/catalog/metno.html) (archive) | 00 06 12 18 | 0 | `det` |
| `arome-norway` | [AROME Norway 2.5 km](https://thredds.met.no/thredds/catalog/metno.html) (archive) | 00 06 12 18 | 0 | `det` |
| `arome-svalbard` | [AROME Svalbard](https://thredds.met.no/thredds/catalog/metno.html) (archive) | 00 06 12 18 | 0 | `det` |
| `barents-depth` | [Barents Sea 2.5 km control](https://thredds.met.no/thredds/catalog/metno.html) | 00 | 0 | `forecast`, `analysis` |
| `barents-eps` | [Barents Sea 2.5 km surface ensemble](https://thredds.met.no/thredds/catalog/metno.html) | 00 06 12 18 | 0 | `member` |
| `barents-eps-archive` | [Barents Sea legacy surface ensemble](https://thredds.met.no/thredds/catalog/metno.html) (archive) | 00 06 12 18 | 0 | `member`, `mean`, `std` |
| `bris-nordic` | [BRIS Nordic ensemble](https://thredds.met.no/thredds/catalog/metno.html) | 00 03 06 09 12 15 18 21 | 0 | `hourly`, `6h` |
| `meps` | [MetCoOp Nordic](https://thredds.met.no/thredds/catalog/metno.html) | 00 03 06 09 12 15 18 21 | 0–66 / 1 h | `det`, `det_vc` |
| `meps-member` | [MetCoOp individual members](https://thredds.met.no/thredds/catalog/metno.html) | Hourly | 0–66 / 1 h | `sfc`, `pl`, `ml`, `hl` |
| `met-nordic` | [Nordic post-processed fields](https://thredds.met.no/thredds) | Hourly | 0 | `forecast`, `analysis` |
| `met-nordic-ltc` | [MET Nordic long-term consistent analysis](https://thredds.met.no/thredds/catalog/metno.html) (archive) | Hourly | 0 | `analysis` |
| `met-nordic-v3` | [MET Nordic analysis v3](https://thredds.met.no/thredds/catalog/metno.html) (archive) | Hourly | 0 | `analysis` |
| `met-nordic-v4` | [MET Nordic analysis v4](https://thredds.met.no/thredds/catalog/metno.html) (archive) | Hourly | 0 | `analysis` |
| `mywave-wam3` | [MyWave WAM 3 km forecast](https://thredds.met.no/thredds/catalog/metno.html) | 06 18 | 0 | `wave`, `spectra` |
| `mywave-wam800` | [MyWave WAM 800 m with currents](https://thredds.met.no/thredds/catalog/metno.html) | 18 | 0 | `finnmark`, `nordnorge`, `midtnorge`, `vestlandet`, `skagerak`, `finnmark-an`, `nordnorge-an`, `midtnorge-an`, `vestlandet-an`, `skagerak-an` |
| `nora10` | [NORA10 atmospheric hindcast](https://thredds.met.no/thredds/catalog/metno.html) (archive) | 00 | 0 | `ta_2m`, `ta_10m`, `ta_30m`, `td_10m`, `td_30m`, `hur_2m`, `pr`, `ps`, `psl`, `albedo`, `cloudcov`, `fog`, `heatfluxes`, `rls`, `rss`, `sic`, `sn`, `tos`, `ts_0m`, `th_850hPa`, `th_925hPa`, `winddir_10m`, `windspeed_10m`, `xy_wind_10m`, `xywind_850hPa`, `xywind_925hPa`, `z1000`, `z500`, `z850`, `z925`, `windspeed_030m`, `windspeed_050m`, `windspeed_080m`, `windspeed_100m`, `windspeed_150m`, `windspeed_200m`, `winddir_030m`, `winddir_050m`, `winddir_080m`, `winddir_150m`, `winddir_200m` |
| `nora10ei` | [NORA10EI wave hindcast](https://thredds.met.no/thredds/catalog/metno.html) (archive) | 00 | 0 | `wam` |
| `nora10ei-annual` | [NORA10EI annual wave hindcast](https://thredds.met.no/thredds/catalog/metno.html) (archive) | 00 | 0 | `wam`, `time` |
| `nora10ei-wind` | [NORA10EI winds](https://thredds.met.no/thredds/catalog/metno.html) (archive) | 00 | 0 | `030m`, `050m`, `080m`, `150m`, `200m` |
| `nora3` | [NORA3 AROME 3 km hindcast](https://thredds.met.no/thredds/catalog/metno.html) (archive) | 00 06 12 18 | 3–9 / 1 h | `fp`, `model`, `sfx`, `full-sfx` |
| `nora3-atmos` | [NORA3 atmospheric subsets](https://thredds.met.no/thredds/catalog/metno.html) (archive) | 00 | 0 | `hourly`, `3hourly`, `wind`, `wind-150m`, `hourly-v1` |
| `nora3-ocean` | [NORA3 ocean 2.4 km](https://thredds.met.no/thredds/catalog/metno.html) (archive) | 00 | 0 | `surface`, `zdepth` |
| `nora3-sealevel` | [NORA3 sea level](https://thredds.met.no/thredds/catalog/metno.html) (archive) | 00 | 0 | `zeta` |
| `nora3-wave` | [NORA3 wave subsets](https://thredds.met.no/thredds/catalog/metno.html) (archive) | 00 | 0 | `wave`, `time-unlimited` |
| `norac-wave` | [NORAC WAVEWATCH III](https://thredds.met.no/thredds/catalog/metno.html) (archive) | 00 | 0 | `field`, `spec` |
| `norkyst-v3` | [NorKyst coastal ocean v3](https://thredds.met.no/thredds/catalog/metno.html) (archive) | 00 | 0 | `zdepth`, `sdepth`, `160-zdepth`, `160-sdepth` |
| `norshelf` | [NorShelf ocean analyses](https://thredds.met.no/thredds/catalog/metno.html) (archive) | 00 | 0 | `avg`, `qck` |
| `topaz5` | [TOPAZ5 Arctic ocean and sea ice](https://thredds.met.no/thredds/catalog/metno.html) | 00 | 0–239 / 1 h | `hourly` |
| `windsurfer` | [MyWave WAM 3 km hindcast](https://thredds.met.no/thredds/catalog/metno.html) (archive) | 00 | 0 | `wave`, `spectra` |
| `ww3-4km` | [MET WAVEWATCH III 4 km](https://thredds.met.no/thredds/catalog/metno.html) | 00 06 12 18 | 0 | `wave`, `poi`, `c0`, `c1`, `c2`, `c3`, `c4`, `c5` |
| `ww3-4km-archive` | [MET WAVEWATCH III 4 km archive](https://thredds.met.no/thredds/catalog/metno.html) (archive) | 00 06 12 18 | 0 | `wave`, `poi`, `c0`, `c1`, `c2`, `c3`, `c4`, `c5` |

## Met Office

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `mogreps-g` | [Global ensemble](https://registry.opendata.aws/met-office-global-deterministic/) | 00 06 12 18 | 0–192 / 1 h | `global-ensemble` |
| `mogreps-uk` | [UK ensemble](https://registry.opendata.aws/met-office-global-deterministic/) | Hourly | 0–120 / 1 h | `uk-ensemble` |
| `ukmo` | [Global deterministic 10 km](https://registry.opendata.aws/met-office-global-deterministic/) | 00 06 12 18 | 0–168 / 1 h | `global-deterministic-10km` |
| `ukmo-wis` | [Met Office global WIS2 tiles](https://registry.opendata.aws/wis2-global-cache/) | 00 12 | 0–144 / 3 h | `forecast`, `analysis` |
| `ukv` | [UK deterministic 2 km](https://registry.opendata.aws/met-office-global-deterministic/) | Hourly | 0–120 / 1 h | `uk-deterministic-2km` |

## Met Éireann

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `harmonie-ie` | [HARMONIE-AROME Ireland 2 km](https://opendata2.met.ie/nwp/) | Hourly | 0–60 / 1 h | `t2m`, `td2m`, `t0m`, `tmax2m`, `tmin2m`, `rain`, `tp`, `cb`, `lgt`, `vis`, `wdir10m`, `ws10m`, `fg10m` |
| `harmonie-ie-wide` | [HARMONIE-AROME Northeast Atlantic and Europe 2 km](https://opendata2.met.ie/nwp/) | Hourly | 0–60 / 1 h | `ws10m`, `wdir10m`, `fg10m`, `q2m`, `r2m`, `tcc`, `hcc`, `mcc`, `lcc`, `pres`, `prate`, `rain`, `z` |

## MeteoAM

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `wipps-it` | [Italian limited-area WIPPS forecast](https://registry.opendata.aws/wis2-global-cache/) | 00 12 | 0–48 / 1 h | `regional` |

## MeteoGalicia

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `chimere-galicia` | [CHIMERE atmospheric chemistry](https://www.meteogalicia.gal/datosred/infoweb/numerico/thredds/Manual_uso_Thredds.pdf) | 00 | 0 | `gal`, `ibe` |
| `mohid-galicia` | [MOHID coastal waters](https://www.meteogalicia.gal/datosred/infoweb/numerico/thredds/Manual_uso_Thredds.pdf) | 00 | 0 | `artabro`, `riasbaixas`, `arousa`, `vigo`, `noiamuros`, `portocoruna`, `portolangosteira` |
| `roms-galicia` | [Regional Ocean Modeling System](https://www.meteogalicia.gal/datosred/infoweb/numerico/thredds/Manual_uso_Thredds.pdf) | 00 | 0 | `romsNovo`, `roms` |
| `swan-galicia` | [SWAN Galicia](https://www.meteogalicia.gal/datosred/infoweb/numerico/thredds/Manual_uso_Thredds.pdf) | 00 | 0 | `galicia` |
| `swan-rias` | [SWAN Rías Baixas and Ártabro](https://www.meteogalicia.gal/datosred/infoweb/numerico/thredds/Manual_uso_Thredds.pdf) | 12 | 0 | `baixas`, `artabro` |
| `swat-galicia` | [SWAT river flow and hydrology](https://www.meteogalicia.gal/datosred/infoweb/numerico/thredds/Manual_uso_Thredds.pdf) | 00 | 0 | `hourlyflow`, `daily` |
| `wrf-galicia` | [WRF-ARW deterministic](https://www.meteogalicia.gal/datosred/infoweb/numerico/thredds/Manual_uso_Thredds.pdf) | 00 12 | 0 | `04km`, `12km`, `36km`, `grib-04km`, `grib-12km`, `grib-36km`, `raw-04km`, `raw-12km`, `raw-36km` |
| `wrf-galicia-1km` | [WRF-ARW nested history](https://www.meteogalicia.gal/datosred/infoweb/numerico/thredds/Manual_uso_Thredds.pdf) (archive) | 00 | 0 | `d02`, `d01` |
| `wrf-galicia-ens` | [WRF-ARW ensemble](https://www.meteogalicia.gal/datosred/infoweb/numerico/thredds/Manual_uso_Thredds.pdf) | 00 | 0 | `04km`, `12km` |
| `ww3-galicia` | [WAVEWATCH III Atlantic and Iberia](https://www.meteogalicia.gal/datosred/infoweb/numerico/thredds/Manual_uso_Thredds.pdf) | 00 12 | 0 | `galicia`, `iberico`, `atn` |

## MeteoSwiss

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `icon-ch1` | [ICON Switzerland 1 km](https://opendatadocs.meteoswiss.ch/e-forecast-data/e2-e3-numerical-weather-forecasting-model) | 00 03 06 09 12 15 18 21 | 0–33 / 1 h | `ctrl`, `perturbed` |
| `icon-ch2` | [ICON Switzerland 2 km](https://opendatadocs.meteoswiss.ch/e-forecast-data/e2-e3-numerical-weather-forecasting-model) | 00 06 12 18 | 0–120 / 1 h | `ctrl`, `perturbed` |
| `kenda-ch1` | [KENDA Switzerland analysis](https://opendatadocs.meteoswiss.ch/e-forecast-data/e2-e3-numerical-weather-forecasting-model) | Hourly | 0 | `ctrl` |

## Météo-France

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `arome` | [AROME France 0.025°](https://meteo.data.gouv.fr/) | 00 06 12 18 | 0–51 / 1 h | `SP1`, `SP2`, `SP3`, `HP1`, `HP2`, `HP3`, `IP1`, `IP2`, `IP3`, `IP4`, `IP5` |
| `arome-hd` | [AROME France 0.01°](https://meteo.data.gouv.fr/) | 00 06 12 18 | 0–51 / 1 h | `SP1`, `SP2`, `SP3`, `HP1` |
| `arome-ifs` | [AROME IFS France 0.025°](https://meteo.data.gouv.fr/) | 00 06 12 18 | 0–51 / 1 h | `SP1`, `SP2`, `SP3`, `HP1`, `HP2`, `HP3`, `IP1`, `IP2`, `IP3`, `IP4`, `IP5` |
| `arome-om` | [AROME Overseas 0.025°](https://meteo.data.gouv.fr/) | 00 06 12 18 | 0–48 / 1 h | `SP1`, `SP2`, `SP3`, `HP1`, `HP2`, `HP3`, `IP1`, `IP2`, `IP3`, `IP4`, `IP5` |
| `arpege` | [ARPEGE Global 0.25°](https://meteo.data.gouv.fr/) | 00 06 12 18 | 0–102 / 1 h | `SP1`, `SP2`, `HP1`, `HP2`, `IP1`, `IP2`, `IP3`, `IP4` |
| `arpege-europe` | [ARPEGE Europe 0.1°](https://meteo.data.gouv.fr/) | 00 06 12 18 | 0–102 / 1 h | `SP1`, `SP2`, `HP1`, `HP2`, `IP1`, `IP2`, `IP3`, `IP4` |
| `hycom2d` | [HYCOM storm surge](https://meteo.data.gouv.fr/) | 00 06 12 18 | 0–51 / 1 h | `MARO`, `MARP`, `WARO`, `WARP` |
| `mfwam` | [Météo-France Wave](https://meteo.data.gouv.fr/) | 00 06 12 18 | 1–102 / 1 h | `01`, `0025` |
| `phealth` | [Public health UV forecast](https://meteo.data.gouv.fr/) | 00 06 12 18 | 0 | `GLOBE025` |
| `ww3` | [WaveWatch III](https://meteo.data.gouv.fr/) | 00 06 12 18 | 0 | `MARO`, `MARP`, `WARP` |

## NASA GMAO

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `geos-cf` | [GEOS Composition Forecast v2](https://gmao.gsfc.nasa.gov/gmao-products/geos-cf/data-access_geos-cf/) | 09 | 0–120 / 1 h | `aqc`, `chm-p23`, `chm`, `ems`, `ghg`, `htf`, `met-p23`, `met`, `sat`, `xgc` |
| `geos-cf-ana` | [GEOS Composition Forecast v2 analysis](https://gmao.gsfc.nasa.gov/gmao-products/geos-cf/data-access_geos-cf/) | Hourly | 0 | `aqc`, `chm-p23`, `chm-v72`, `chm`, `ems`, `ghg`, `htf`, `met-p23`, `met-v72`, `met`, `oxi`, `sat`, `str`, `xgc` |
| `geos-fp` | [GEOS Forward Processing forecast](https://portal.nccs.nasa.gov/datashare/gmao/geos-fp/) | 00 06 12 18 | 0–240 / 1 h | `tavg1_2d_slv_Nx`, `inst1_2d_hwl_Nx`, `inst1_2d_lfo_Nx`, `inst1_2d_smp_Nx`, `inst1_2d_wwi_Nx`, `inst3_2d_met_Nx`, `inst3_2d_smp_Nx`, `inst3_3d_aer_Np`, `inst3_3d_aer_Nv`, `inst3_3d_asm_Cp`, `inst3_3d_asm_Np`, `inst3_3d_asm_Nv`, `inst3_3d_chm_Np`, `inst3_3d_ext_Np`, `inst3_3d_tag_Np`, `inst_30mn_met_c0720sfc`, `tavg1_2d_flx_Nx`, `tavg1_2d_lfo_Nx`, `tavg1_2d_lnd_Nx`, `tavg1_2d_rad_Nx`, `tavg3_2d_adg_Nx`, `tavg3_2d_aer_Nx`, `tavg3_2d_smp_Nx`, `tavg3_3d_asm_Nv` |
| `geos-fp-das` | [GEOS Forward Processing assimilation](https://portal.nccs.nasa.gov/datashare/gmao/geos-fp/) | Hourly | 0 | `tavg1_2d_slv_Nx`, `inst1_2d_lfo_Nx`, `inst1_2d_smp_Nx`, `inst3_2d_asm_Nx`, `inst3_2d_smp_Nx`, `inst3_3d_aer_Nv`, `inst3_3d_asm_Np`, `inst3_3d_asm_Nv`, `inst3_3d_chm_Nv`, `inst_1hr_ctm_c0720_v72`, `tavg1_2d_flx_Nx`, `tavg1_2d_lfo_Nx`, `tavg1_2d_lnd_Nx`, `tavg1_2d_mdt_Nx`, `tavg1_2d_ocn_Nx`, `tavg1_2d_rad_Nx`, `tavg3_2d_adg_Nx`, `tavg3_2d_aer_Nx`, `tavg3_2d_chm_Nx`, `tavg3_2d_smp_Nx`, `tavg3_3d_asm_Nv`, `tavg3_3d_cld_Nv`, `tavg3_3d_lsf_Ne`, `tavg3_3d_lsf_Nv`, `tavg3_3d_mst_Ne`, `tavg3_3d_mst_Nv`, `tavg3_3d_nav_Ne`, `tavg3_3d_nav_Nv`, `tavg3_3d_odt_Nv`, `tavg3_3d_qdt_Nv`, `tavg3_3d_rad_Nv`, `tavg3_3d_tdt_Nv`, `tavg3_3d_trb_Ne`, `tavg3_3d_udt_Nv`, `tavg_1hr_ctm_c0720_v72` |
| `geos-s2s` | [GEOS Subseasonal to Seasonal v3](https://gmao.gsfc.nasa.gov/gmao-products/geos-s2s-3/overview_geos-s2s-3/) (archive) | 00 | 0 | `subc`, `nmme`, `atm-river`, `pm25` |

## NCEI

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `eta-ncei` | [North American Eta](https://www.ncei.noaa.gov/products/weather-climate-models/north-american-mesoscale) (archive) | 00 06 12 18 | 0–60 / 3 h | `meso-eta_212`, `meso-eta_211`, `meso-eta_215`, `meso-eta_218`, `early-eta_212` |
| `gefs-ncei` | [Global Ensemble Forecast System archive](https://www.ncei.noaa.gov/oa/prod-model/index.html) (archive) | 00 06 12 18 | 0–384 / 6 h | `a-1p00`, `b-1p00`, `a-2p50`, `b-2p50` |
| `gfs-ncei` | [GFS historical analyses and forecasts](https://www.ncei.noaa.gov/products/weather-climate-models/global-forecast) (archive) | 00 06 12 18 | 0–384 / 3 h | `0p50-anl`, `1p00-anl`, `1p00-fcst`, `0p50-fcst` |
| `nam-ncei` | [North American Mesoscale archive](https://www.ncei.noaa.gov/products/weather-climate-models/north-american-mesoscale) (archive) | 00 06 12 18 | 0–84 / 1 h | `218`, `218anl` |
| `nmme-cancm3` | [NMME Canadian Coupled Climate Model 3](https://www.ncei.noaa.gov/products/weather-climate-models/north-american-multi-model) (archive) | 00 | 0 | `daily` |
| `nmme-cancm4` | [NMME Canadian Coupled Climate Model 4](https://www.ncei.noaa.gov/products/weather-climate-models/north-american-multi-model) (archive) | 00 | 0 | `daily` |
| `nmme-ccsm4` | [NMME Community Climate System Model 4](https://www.ncei.noaa.gov/products/weather-climate-models/north-american-multi-model) (archive) | 00 | 0 | `daily` |
| `nmme-cfsv2` | [NMME Climate Forecast System v2](https://www.ncei.noaa.gov/products/weather-climate-models/north-american-multi-model) (archive) | 00 06 12 18 | 0 | `6hour` |
| `nmme-gemnemo` | [NMME GEM-NEMO](https://www.ncei.noaa.gov/products/weather-climate-models/north-american-multi-model) (archive) | 00 | 0 | `daily` |
| `nmme-geos5` | [NMME GEOS-5](https://www.ncei.noaa.gov/products/weather-climate-models/north-american-multi-model) (archive) | 09 | 0 | `daily` |
| `rap-ncei` | [Rapid Refresh historical](https://www.ncei.noaa.gov/products/weather-climate-models/rapid-refresh-update) (archive) | Hourly | 0–51 / 1 h | `130`, `252`, `130anl`, `252anl` |
| `ruc` | [Rapid Update Cycle](https://www.ncei.noaa.gov/products/weather-climate-models/rapid-refresh-update) (archive) | Hourly | 0–12 / 1 h | `130anl`, `252anl`, `130`, `211`, `236`, `252` |

## NOAA

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `557ww` | [557th Weather Wing global guidance](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 12 | 0–384 / 6 h | `global` |
| `aigefs` | [AI Global Ensemble Forecast System](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 06 12 18 | 0–384 / 6 h | `sfc`, `pres` |
| `aigfs` | [Artificial Intelligence Global Forecast System](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 06 12 18 | 0–384 / 6 h | `sfc`, `pres` |
| `aqm` | [Air Quality Model](https://www.nco.ncep.noaa.gov/pmb/products/) | 06 12 | 0 | `ave_1hr_o3`, `ave_1hr_pm25`, `ave_8hr_o3`, `ave_1hr_o3_bc`, `ave_1hr_pm25_bc` |
| `cbofs` | [Chesapeake Bay OFS](https://tidesandcurrents.noaa.gov/ofs/ofs_faq.html) | 00 06 12 18 | 0–48 / 1 h | `fields`, `regulargrid`, `stations.forecast`, `stations.nowcast`, `met.forecast`, `met.nowcast` |
| `ccpa` | [Climatology-Calibrated Precipitation Analysis](https://www.nco.ncep.noaa.gov/pmb/products/) | Hourly | 0 | `01h`, `03h`, `06h` |
| `cfs` | [Climate Forecast System v2](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 06 12 18 | 0–6600 / 6 h | `pgb`, `flx`, `ocn`, `ipv`, `spl` |
| `cfs-monthly` | [Climate Forecast System v2 monthly means](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 06 12 18 | 0–7344 / 6 h | `pgbf`, `flxf`, `ipvf`, `ocnf`, `ocnh` |
| `cfs-time` | [Climate Forecast System v2 time series](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 06 12 18 | 0 | `daily` |
| `ciofs` | [Cook Inlet OFS](https://tidesandcurrents.noaa.gov/ofs/ofs_faq.html) | 00 06 12 18 | 0–48 / 1 h | `fields`, `regulargrid`, `stations.forecast`, `stations.nowcast`, `met.forecast`, `met.nowcast` |
| `cip` | [Current Icing Product](https://www.nco.ncep.noaa.gov/pmb/products/) | Hourly | 0 | `3km` |
| `core` | [Conventional Observation Reanalysis](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 03 06 09 12 15 18 21 | 0–3 / 3 h | `anl`, `f003` |
| `dafs` | [Domestic Aviation Forecast System](https://www.nco.ncep.noaa.gov/pmb/products/) | Hourly | 0–18 / 1 h | `gtg.conus`, `ifi.conus`, `ifi.ak` |
| `dbofs` | [Delaware Bay OFS](https://tidesandcurrents.noaa.gov/ofs/ofs_faq.html) | 00 06 12 18 | 0–48 / 1 h | `fields`, `regulargrid`, `stations.forecast`, `stations.nowcast`, `met.forecast`, `met.nowcast` |
| `dustcs` | [HYSPLIT dust guidance](https://www.nco.ncep.noaa.gov/pmb/products/) | 06 12 | 0 | `sfc`, `pbl`, `sfc-227`, `pbl-227` |
| `eagle` | [EAGLE experimental deterministic forecast](https://registry.opendata.aws/noaa-nws-graphcastgfs-pds/) | 00 06 12 18 | 0–384 / 6 h | `sfc`, `pres` |
| `eagle-ens` | [EAGLE experimental ensemble](https://registry.opendata.aws/noaa-nws-graphcastgfs-pds/) | 00 06 12 18 | 0–384 / 6 h | `sfc`, `pres` |
| `enkfgdas` | [GDAS ensemble surface forecasts](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 06 12 18 | 3–9 / 3 h | `sfc` |
| `fourcastnet` | [FourCastNet GFS](https://registry.opendata.aws/noaa-nws-fourcastnetgfs/) (archive) | 00 06 12 18 | 0–240 / 6 h | `0p25` |
| `gdas` | [Global Data Assimilation System](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 06 12 18 | 0–9 / 3 h | `pgrb2.0p25`, `pgrb2.1p00`, `pgrb2.1p00.anl`, `atm`, `sfc`, `sfluxgrb` |
| `gdas-wave` | [GDAS Wave](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 06 12 18 | 0–9 / 1 h | `global.0p25`, `global.0p16`, `arctic.9km`, `atlocn.0p16`, `epacif.0p16`, `gsouth.0p25`, `wcoast.0p16` |
| `gefs` | [Global Ensemble Forecast System](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 06 12 18 | 0–840 / 3 h | `atmos.5`, `atmos.5b`, `atmos.25` |
| `gefs-chem` | [GEFS Aerosols](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 06 12 18 | 0–120 / 3 h | `a2d_0p25`, `a3d_0p50` |
| `gefs-reforecast` | [GEFS v12 reforecast](https://registry.opendata.aws/noaa-gefs-reforecast/) (archive) | 00 | 0 | `1-10`, `10-16`, `10-35` |
| `gefs-wave` | [GEFS Wave](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 06 12 18 | 0–384 / 3 h | `global.0p25` |
| `gefs-wave-reforecast` | [GEFS v12 wave reforecast](https://registry.opendata.aws/noaa-wave-ensemble-reforecast/) (archive) | 00 | 0 | `global.0p25` |
| `gfs` | [Global Forecast System](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 06 12 18 | 0–384 / 1 h | `pgrb2.0p25`, `pgrb2.0p50`, `pgrb2.1p00`, `pgrb2b.0p25`, `pgrb2b.0p50`, `pgrb2b.1p00`, `pgrb2full.0p50`, `sfluxgrb`, `goessimpgrb2.0p25`, `pgrb2.0p25.anl`, `pgrb2.0p50.anl`, `pgrb2.1p00.anl`, `atm`, `sfc` |
| `gfs-wave` | [GFS Wave](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 06 12 18 | 0–384 / 1 h | `global.0p25`, `global.0p16`, `arctic.9km`, `atlocn.0p16`, `epacif.0p16`, `gsouth.0p25`, `wcoast.0p16` |
| `glmp` | [Gridded LAMP hourly guidance](https://vlab.noaa.gov/web/mdl/gridded-lamp) | Hourly | 0–38 / 1 h | `conus`, `alaska` |
| `glmp-fields` | [Gridded LAMP CONUS variable bundles](https://vlab.noaa.gov/web/mdl/gridded-lamp) | Hourly | 0 | `forecast`, `analysis` |
| `glmp-subh` | [Gridded LAMP subhourly CONUS](https://vlab.noaa.gov/web/mdl/gridded-lamp) | Every 15 min | 0–6 / 1 h | `15`, `30`, `45`, `00` |
| `glwu` | [Great Lakes Wave Unstructured](https://www.nco.ncep.noaa.gov/pmb/products/) | 01 07 13 19 | 0 | `grlc_2p5km`, `grlc_2p5km_lc`, `grlc_2p5km_sr`, `grlc_2p5km_lc_sr`, `grlr_500m`, `grlr_500m_lc` |
| `gomofs` | [Gulf of Maine OFS](https://tidesandcurrents.noaa.gov/ofs/ofs_faq.html) | 00 06 12 18 | 0–72 / 1 h | `fields`, `regulargrid`, `2ds`, `stations.forecast`, `stations.nowcast`, `met.forecast`, `met.nowcast` |
| `graphcastgfs` | [GraphCast GFS](https://registry.opendata.aws/noaa-nws-graphcastgfs-pds/) (archive) | 00 06 12 18 | 0–384 / 6 h | `forecasts_13_levels` |
| `gtgn` | [Graphical Turbulence Guidance Nowcast](https://www.nco.ncep.noaa.gov/pmb/products/) | Hourly | 0 | `00`, `15`, `30`, `45` |
| `hafs` | [Hurricane Analysis and Forecast System](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 06 12 18 | 0–126 / 3 h | `hfsa`, `hfsb` |
| `hgefs` | [Hybrid Global Ensemble Forecast System](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 06 12 18 | 0–384 / 6 h | `sfc.avg`, `pres.avg`, `sfc.spr`, `pres.spr` |
| `hiresw` | [High Resolution Window Guam](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 12 | 0–48 / 1 h | `arw_2p5km`, `fv3_2p5km`, `arw_5km`, `fv3_5km` |
| `href-ensemble` | [HREF combined ensemble grids, CONUS](https://www.emc.ncep.noaa.gov/users/meg/href/) (archive) | 00 12 | 1–48 / 1 h | `mean`, `avrg`, `pmmn`, `lpmm`, `prob`, `sprd`, `eas`, `ffri` |
| `hrrr` | [High-Resolution Rapid Refresh](https://www.nco.ncep.noaa.gov/pmb/products/) | Hourly | 0–48 / 1 h | `sfc`, `prs`, `nat`, `subh` |
| `hrrr-ak` | [High-Resolution Rapid Refresh Alaska](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 03 06 09 12 15 18 21 | 0–48 / 1 h | `sfc`, `prs`, `nat`, `subh` |
| `leofs` | [Lake Erie OFS](https://tidesandcurrents.noaa.gov/ofs/ofs_faq.html) | 00 06 12 18 | 0–120 / 1 h | `fields`, `regulargrid`, `stations.forecast`, `stations.nowcast`, `met.forecast`, `met.nowcast`, `hflux.forecast`, `hflux.nowcast` |
| `lmhofs` | [Lake Michigan and Huron OFS](https://tidesandcurrents.noaa.gov/ofs/ofs_faq.html) | 00 06 12 18 | 0–120 / 1 h | `fields`, `regulargrid`, `stations.forecast`, `stations.nowcast`, `met.forecast`, `met.nowcast`, `hflux.forecast`, `hflux.nowcast` |
| `loofs` | [Lake Ontario OFS](https://tidesandcurrents.noaa.gov/ofs/ofs_faq.html) | 00 06 12 18 | 0–120 / 1 h | `fields`, `regulargrid`, `stations.forecast`, `stations.nowcast`, `met.forecast`, `met.nowcast`, `hflux.forecast`, `hflux.nowcast` |
| `lsofs` | [Lake Superior OFS](https://tidesandcurrents.noaa.gov/ofs/ofs_faq.html) | 00 06 12 18 | 0–120 / 1 h | `fields`, `regulargrid`, `stations.forecast`, `stations.nowcast`, `met.forecast`, `met.nowcast`, `hflux.forecast`, `hflux.nowcast` |
| `naefs` | [North American Ensemble Forecast System](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 06 12 18 | 3–384 / 3 h | `avg`, `spr`, `mode`, `10pt`, `50pt`, `90pt` |
| `nam` | [North American Mesoscale](https://www.nco.ncep.noaa.gov/pmb/products/) (archive) | 00 06 12 18 | 0–84 / 1 h | `awphys`, `awip12`, `awip32`, `conusnest.hires`, `alaskanest.hires`, `hawaiinest.hires`, `priconest.hires`, `firewxnest.hires`, `afwaca`, `afwahi`, `awak3d`, `awip20`, `awip3d`, `awipak`, `awiphi`, `awp211`, `awp242`, `bgrd3d`, `bgrdsf`, `goes218`, `goes221`, `goes243`, `grbgrd` |
| `nbm` | [National Blend of Models](https://www.nco.ncep.noaa.gov/pmb/products/) | Hourly | 1–264 / 1 h | `core`, `qmd` |
| `ndfd` | [National Digital Forecast Database](https://vlab.noaa.gov/web/mdl/ndfd-grid-data) | Every 1 min | 0 | `conus`, `alaska`, `hawaii`, `guam`, `puertori`, `oceanic`, `conus-5km`, `alaska-6km`, `puertori-88`, `conus-extended`, `conus-90d`, `conus-30d`, `conus-14d`, `alaska-extended`, `alaska-90d`, `alaska-30d`, `alaska-14d`, `hawaii-extended`, `guam-extended`, `puertori-extended`, `oceanic-extended`, `conus-5km-extended`, `conus-5km-90d`, `conus-5km-30d`, `conus-5km-14d`, `alaska-6km-extended`, `alaska-6km-90d`, `alaska-6km-30d`, `alaska-6km-14d` |
| `ngofs2` | [Northern Gulf OFS](https://tidesandcurrents.noaa.gov/ofs/ofs_faq.html) | 03 09 15 21 | 0–48 / 1 h | `fields`, `regulargrid`, `2ds`, `stations.forecast`, `stations.nowcast`, `met.forecast`, `met.nowcast` |
| `nldas` | [North American Land Data Assimilation forcing](https://www.emc.ncep.noaa.gov/emc/pages/numerical_forecast_systems/nldas.php) | Hourly | 0 | `force-a`, `force-b` |
| `nldas-mosaic` | [NLDAS Mosaic](https://www.emc.ncep.noaa.gov/emc/pages/numerical_forecast_systems/nldas.php) | Hourly | 0 | `land`, `streamflow` |
| `nldas-noah` | [NLDAS Noah](https://www.emc.ncep.noaa.gov/emc/pages/numerical_forecast_systems/nldas.php) | Hourly | 0 | `land`, `streamflow` |
| `nldas-sac` | [NLDAS Sacramento](https://www.emc.ncep.noaa.gov/emc/pages/numerical_forecast_systems/nldas.php) | Hourly | 0 | `land`, `streamflow` |
| `nldas-vic` | [NLDAS Variable Infiltration Capacity](https://www.emc.ncep.noaa.gov/emc/pages/numerical_forecast_systems/nldas.php) | Hourly | 0 | `land`, `streamflow` |
| `nsst` | [Real-time global sea surface temperature](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 | 0 | `0.083`, `0.083-awips`, `0.5` |
| `nwm` | [National Water Model short range](https://www.nco.ncep.noaa.gov/pmb/products/) | Hourly | 1–18 / 1 h | `channel_rt`, `land`, `reservoir`, `terrain_rt` |
| `nwm-analysis` | [National Water Model analysis](https://www.nco.ncep.noaa.gov/pmb/products/) | Hourly | 0 | `channel_rt`, `land`, `reservoir`, `terrain_rt` |
| `nwm-long` | [National Water Model long range](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 06 12 18 | 6–720 / 6 h | `channel_rt`, `land`, `reservoir` |
| `nwm-medium` | [National Water Model medium range](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 06 12 18 | 1–240 / 1 h | `channel_rt`, `land`, `reservoir`, `terrain_rt` |
| `nwps` | [Nearshore Wave Prediction System](https://www.nco.ncep.noaa.gov/pmb/products/nwps/) | Hourly | 0 | `aer-cg1`, `aer-cg0`, `aer-cg2`, `aer-cg3`, `afg-cg1`, `afg-cg2`, `afg-cg3`, `ajk-cg1`, `ajk-cg0`, `ajk-cg2`, `ajk-cg3`, `alu-cg1`, `alu-cg0`, `alu-cg2`, `alu-cg3`, `akq-cg1`, `akq-cg0`, `box-cg1`, `box-cg0`, `box-cg2`, `car-cg1`, `car-cg0`, `car-cg2`, `car-cg3`, `chs-cg1`, `chs-cg0`, `chs-cg2`, `chs-cg3`, `gyx-cg1`, `gyx-cg0`, `gyx-cg2`, `gyx-cg3`, `ilm-cg1`, `ilm-cg0`, `lwx-cg1`, `lwx-cg0`, `mhx-cg1`, `mhx-cg0`, `mhx-cg2`, `mhx-cg3`, `mhx-cg4`, `mhx-cg5`, `okx-cg1`, `okx-cg0`, `okx-cg2`, `okx-cg3`, `okx-cg4`, `phi-cg1`, `phi-cg0`, `phi-cg2`, `phi-cg3`, `gum-cg1`, `gum-cg0`, `gum-cg2`, `gum-cg3`, `gum-cg4`, `hfo-cg1`, `hfo-cg0`, `hfo-cg2`, `hfo-cg3`, `hfo-cg4`, `hfo-cg5`, `bro-cg1`, `bro-cg0`, `crp-cg1`, `crp-cg0`, `hgx-cg1`, `hgx-cg0`, `hgx-cg2`, `jax-cg1`, `jax-cg0`, `jax-cg2`, `jax-cg3`, `jax-cg4`, `jax-cg5`, `key-cg1`, `key-cg0`, `key-cg2`, `lch-cg1`, `lch-cg0`, `lix-cg1`, `lix-cg0`, `lix-cg2`, `mfl-cg1`, `mfl-cg0`, `mfl-cg2`, `mfl-cg3`, `mfl-cg4`, `mfl-cg5`, `mlb-cg1`, `mlb-cg0`, `mlb-cg2`, `mob-cg1`, `mob-cg0`, `mob-cg2`, `mob-cg3`, `mob-cg4`, `mob-cg5`, `sju-cg1`, `sju-cg0`, `sju-cg2`, `sju-cg3`, `tae-cg1`, `tae-cg0`, `tae-cg2`, `tae-cg3`, `tae-cg4`, `tae-cg5`, `tbw-cg1`, `tbw-cg0`, `tbw-cg2`, `eka-cg1`, `eka-cg0`, `eka-cg2`, `eka-cg3`, `lox-cg1`, `lox-cg0`, `lox-cg2`, `lox-cg3`, `mfr-cg1`, `mfr-cg0`, `mfr-cg2`, `mfr-cg3`, `mfr-cg4`, `mfr-cg5`, `mtr-cg1`, `mtr-cg0`, `mtr-cg2`, `mtr-cg3`, `mtr-cg4`, `pqr-cg1`, `pqr-cg0`, `pqr-cg2`, `pqr-cg3`, `pqr-cg4`, `pqr-cg5`, `sew-cg1`, `sew-cg0`, `sew-cg2`, `sew-cg3`, `sgx-cg1`, `sgx-cg0`, `sgx-cg2`, `sgx-cg3` |
| `nyofs` | [New York and New Jersey OFS](https://tidesandcurrents.noaa.gov/ofs/ofs_faq.html) | 05 11 17 23 | 0 | `fields.forecast`, `fields.nowcast`, `stations.forecast`, `stations.nowcast` |
| `petss` | [Probabilistic Extra-Tropical Storm Surge](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 06 12 18 | 0 | `mean`, `min`, `max`, `e10`, `e20`, `e30`, `e40`, `e50`, `e90` |
| `pmlgefs` | [Prototype machine learning ensemble](https://registry.opendata.aws/noaa-nws-graphcastgfs-pds/) (archive) | 00 06 12 18 | 0–384 / 6 h | `forecast`, `input` |
| `rap` | [Rapid Refresh](https://www.nco.ncep.noaa.gov/pmb/products/) | Hourly | 0–51 / 1 h | `awp130pgrb`, `awp130bgrb`, `awp252pgrb`, `awp252bgrb`, `awp236pgrb`, `awp200`, `awp242`, `awp243`, `awip32`, `wrfprs`, `wrfnat`, `wrfmsl` |
| `refs` | [Regional Ensemble Forecast System](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 06 12 18 | 1–60 / 1 h | `mean`, `avrg`, `eas`, `ffri`, `lpmm`, `pmmn`, `prob`, `sprd` |
| `rrfs` | [Rapid Refresh Forecast System](https://www.nco.ncep.noaa.gov/pmb/products/) | Hourly | 0–84 / 1 h | `2dfld`, `prslev`, `subh` |
| `rrfs-awips` | [RRFS North America AWIPS subset 3 km](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 06 12 18 | 0–84 / 3 h | `2dfld` |
| `rrfs-ens` | [RRFS ensemble members](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 06 12 18 | 0–60 / 1 h | `2dfld`, `prslev` |
| `rrfs-firewx` | [RRFS fire weather nest 1.5 km](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 06 12 18 | 0–36 / 1 h | `2dfld`, `prslev` |
| `rrfs-retro` | [RRFS retrospective forecasts](https://registry.opendata.aws/noaa-rrfs/) (archive) | 00 06 12 18 | 0–84 / 1 h | `prslev` |
| `rtma` | [Real-Time Mesoscale Analysis](https://www.nco.ncep.noaa.gov/pmb/products/) | Hourly | 0 | `anl`, `err`, `ges`, `pcp` |
| `rtma-ru` | [Rapid Update RTMA](https://www.nco.ncep.noaa.gov/pmb/products/) | Hourly | 0 | `anl`, `ges` |
| `rtofs` | [Real-Time Ocean Forecast System](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 | 0–192 / 1 h | `prog`, `diag`, `ice` |
| `seaice-analysis` | [NCEP sea ice analysis](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 | 0 | `grb`, `5min`, `engice`, `north12psg`, `northpsg`, `south12psg`, `southpsg` |
| `sfbofs` | [San Francisco Bay OFS](https://tidesandcurrents.noaa.gov/ofs/ofs_faq.html) | 03 09 15 21 | 0–48 / 1 h | `fields`, `regulargrid`, `stations.forecast`, `stations.nowcast`, `met.forecast`, `met.nowcast` |
| `sjrofs` | [St. Johns River OFS](https://tidesandcurrents.noaa.gov/ofs/ofs_faq.html) | 05 11 17 23 | 0 | `fields.forecast`, `fields.nowcast`, `stations.forecast`, `stations.nowcast` |
| `sref-ensemble` | [SREF combined ensemble grids](https://www.nco.ncep.noaa.gov/pmb/products/sref/) (archive) | 03 09 15 21 | 0 | `212-3h-mean`, `212-3h-spread`, `212-3h-prob`, `212-3h-min`, `212-3h-max`, `212-3h-mod`, `212-3h-p10`, `212-3h-p25`, `212-3h-p50`, `212-3h-p75`, `212-3h-p90`, `212-1h-mean`, `212-1h-spread`, `212-1h-prob`, `212-1h-min`, `212-1h-max`, `212-1h-mod`, `212-1h-p10`, `212-1h-p25`, `212-1h-p50`, `212-1h-p75`, `212-1h-p90`, `132-3h-mean`, `132-3h-spread`, `132-3h-prob`, `132-3h-min`, `132-3h-max`, `132-3h-mod`, `132-3h-p10`, `132-3h-p25`, `132-3h-p50`, `132-3h-p75`, `132-3h-p90`, `216-3h-mean`, `216-3h-spread`, `216-3h-prob`, `216-3h-min`, `216-3h-max`, `216-3h-mod`, `216-3h-p10`, `216-3h-p25`, `216-3h-p50`, `216-3h-p75`, `216-3h-p90` |
| `sscofs` | [Salish Sea and Columbia River OFS](https://tidesandcurrents.noaa.gov/ofs/ofs_faq.html) | 03 09 15 21 | 0–72 / 1 h | `fields`, `regulargrid`, `stations.forecast`, `stations.nowcast`, `met.forecast`, `met.nowcast` |
| `stage4` | [Stage IV precipitation analysis](https://www.nco.ncep.noaa.gov/pmb/products/) | Hourly | 0 | `conus.01h`, `conus.06h`, `conus.24h`, `pr.01h`, `pr.06h`, `pr.24h`, `ak.06h`, `ak.24h` |
| `stofs` | [Global Surge and Tide Operational Forecast System](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 06 12 18 | 0–180 / 1 h | `conus.east`, `conus.west`, `alaska`, `guam`, `hawaii`, `northpacific`, `puertori` |
| `tbofs` | [Tampa Bay OFS](https://tidesandcurrents.noaa.gov/ofs/ofs_faq.html) | 00 06 12 18 | 0–48 / 1 h | `fields`, `regulargrid`, `stations.forecast`, `stations.nowcast`, `met.forecast`, `met.nowcast` |
| `urma` | [Unrestricted Mesoscale Analysis](https://www.nco.ncep.noaa.gov/pmb/products/) | Hourly | 0 | `anl`, `err`, `ges`, `pcp_01`, `pcp_01_mask`, `pcp_06`, `pcp_06_mask` |
| `uvi` | [UV index guidance](https://www.nco.ncep.noaa.gov/pmb/products/) | 12 | 1–120 / 1 h | `uv`, `uvucs`, `noontime` |
| `wcofs` | [West Coast OFS](https://tidesandcurrents.noaa.gov/ofs/ofs_faq.html) | 03 | 0–72 / 1 h | `fields`, `regulargrid`, `2ds`, `stations.forecast`, `stations.nowcast`, `met.forecast`, `met.nowcast` |

## NOAA / CIRA

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `aurora` | [Aurora](https://registry.opendata.aws/aiwp/) | 00 12 | 0 | `gfs`, `ifs` |
| `fourcastnet-v1` | [FourCastNet v1 GFS reforecast](https://registry.opendata.aws/aiwp/) (archive) | 00 06 12 18 | 0 | `gfs` |
| `fourcastnet-v2` | [FourCastNet v2](https://registry.opendata.aws/aiwp/) | 00 12 | 0 | `gfs`, `ifs` |
| `graphcast` | [GraphCast](https://registry.opendata.aws/aiwp/) | 00 12 | 0 | `gfs`, `ifs` |
| `pangu` | [Pangu-Weather](https://registry.opendata.aws/aiwp/) | 00 12 | 0 | `gfs`, `ifs` |

## NOAA ARL

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `armr-arl` | [Argentina ARMR sample](https://www.ready.noaa.gov/archives.php) (archive) | 12 | 0 | `regional` |
| `cfsr-arl` | [CFSR October 1994 subset](https://www.ready.noaa.gov/archives.php) (archive) | 00 | 0 | `global` |
| `edas-arl` | [Eta Data Assimilation System](https://www.ready.noaa.gov/archives.php) (archive) | 00 | 0 | `40km`, `80km` |
| `fnl-arl` | [Final hemispheric analyses](https://www.ready.noaa.gov/archives.php) (archive) | 00 | 0 | `nh`, `sh` |
| `gdas-arl` | [Global Data Assimilation System](https://www.ready.noaa.gov/archives.php) (archive) | 00 | 0 | `1p00`, `0p50` |
| `gefs-ready` | [GEFS packed ensemble forecasts](https://www.ready.noaa.gov/data/forecast/) | 00 06 12 18 | 0–360 / 3 h | `0p50` |
| `gfs-arl` | [Global Forecast System daily composites](https://www.ready.noaa.gov/archives.php) (archive) | 00 | 0 | `0p25`, `0p25-v1` |
| `gfs-ready` | [GFS packed forecasts](https://www.ready.noaa.gov/data/forecast/) | 00 06 12 18 | 0–384 / 3 h | `0p25`, `1p00` |
| `hrrr-arl` | [High Resolution Rapid Refresh composites](https://www.ready.noaa.gov/archives.php) (archive) | 00 06 12 18 | 0 | `conus`, `conus-v1` |
| `hrrr-ready` | [HRRR packed forecasts](https://www.ready.noaa.gov/data/forecast/) | Hourly | 0–18 / 1 h | `sigma`, `pressure` |
| `jma-precip-2011` | [Japan precipitation analysis March 2011](https://www.ready.noaa.gov/archives.php) (archive) | Every 30 min | 0 | `precip` |
| `mm5-arl` | [MM5 METREX experiment](https://www.ready.noaa.gov/archives.php) (archive) | 00 | 0 | `4km` |
| `msm-2011` | [Japan Mesoscale Model March analyses](https://www.ready.noaa.gov/archives.php) (archive) | 00 03 06 09 12 15 18 21 | 0 | `land`, `sst`, `hybrid` |
| `nam-arl` | [North American Mesoscale composites](https://www.ready.noaa.gov/archives.php) (archive) | 00 | 0 | `12km`, `conus`, `ak`, `hi` |
| `narr-arl` | [North American Regional Reanalysis](https://www.ready.noaa.gov/archives.php) (archive) | 00 | 0 | `narr` |
| `ngm-arl` | [Nested Grid Model](https://www.ready.noaa.gov/archives.php) (archive) | 00 | 0 | `ngm` |
| `reanalysis-arl` | [NCEP/NCAR Reanalysis](https://www.ready.noaa.gov/archives.php) (archive) | 00 | 0 | `global` |
| `refs-ready` | [Rapid Refresh ensemble packed forecasts](https://www.ready.noaa.gov/data/forecast/) | 00 06 12 18 | 0–35 / 1 h | `conus`, `ak`, `hi`, `pr` |
| `rrfs-arl` | [Rapid Refresh Forecast System composites](https://www.ready.noaa.gov/archives.php) (archive) | 00 06 12 18 | 0 | `conus`, `ak`, `hi`, `pr` |
| `rrfs-ready` | [RRFS packed forecasts](https://www.ready.noaa.gov/data/forecast/) | 00 06 12 18 | 0–84 / 1 h | `conus`, `ak`, `hi`, `pr`, `na`, `firewx` |
| `wrf-captex` | [WRF CAPTEX experiment](https://www.ready.noaa.gov/archives.php) (archive) | 07 12 06 | 0 | `pbl1a` |
| `wrf-costex` | [WRF COSTEX experiment](https://www.ready.noaa.gov/archives.php) (archive) | 18 14 | 0 | `d03` |
| `wrf-nardda` | [NARDDA WRF hourly subset](https://www.ready.noaa.gov/archives.php) (archive) | Hourly | 0 | `27km` |
| `wrf27-arl` | [WRF 27 km retrospective](https://www.ready.noaa.gov/archives.php) (archive) | 00 | 0 | `avg`, `inst` |

## NOAA CPC

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `cpc-cancm4i` | [NMME CanCM4i](https://www.cpc.ncep.noaa.gov/products/NMME/) (archive) | 00 | 0 | `anomaly`, `mean`, `mean-anomaly`, `climatology` |
| `cpc-canesm5` | [NMME CanESM5](https://www.cpc.ncep.noaa.gov/products/NMME/) | 00 | 0 | `forecast`, `anomaly`, `mean`, `mean-anomaly` |
| `cpc-ccsm4` | [NMME NCAR Community Climate System Model 4](https://www.cpc.ncep.noaa.gov/products/NMME/) | 00 | 0 | `forecast`, `anomaly`, `mean`, `mean-anomaly`, `climatology`, `grib-mean`, `grib-mean-anomaly`, `grib-member` |
| `cpc-cesm1` | [NMME NCAR Community Earth System Model 1](https://www.cpc.ncep.noaa.gov/products/NMME/) | 00 | 0 | `forecast`, `anomaly`, `mean`, `mean-anomaly` |
| `cpc-cfsv1` | [NMME Climate Forecast System v1](https://www.cpc.ncep.noaa.gov/products/NMME/) (archive) | 00 | 0 | `grib-mean`, `grib-mean-anomaly` |
| `cpc-cfsv2` | [NMME Climate Forecast System v2](https://www.cpc.ncep.noaa.gov/products/NMME/) | 00 | 0 | `forecast`, `anomaly`, `mean`, `mean-anomaly`, `climatology`, `grib-mean`, `grib-mean-anomaly`, `grib-member` |
| `cpc-cmc1` | [NMME CMC1](https://www.cpc.ncep.noaa.gov/products/NMME/) (archive) | 00 | 0 | `grib-mean`, `grib-mean-anomaly` |
| `cpc-cmc2` | [NMME CMC2](https://www.cpc.ncep.noaa.gov/products/NMME/) (archive) | 00 | 0 | `grib-mean`, `grib-mean-anomaly` |
| `cpc-echama` | [NMME ECHAM A](https://www.cpc.ncep.noaa.gov/products/NMME/) (archive) | 00 | 0 | `grib-mean`, `grib-mean-anomaly` |
| `cpc-echamf` | [NMME ECHAM F](https://www.cpc.ncep.noaa.gov/products/NMME/) (archive) | 00 | 0 | `grib-mean`, `grib-mean-anomaly` |
| `cpc-flor` | [NMME GFDL FLOR](https://www.cpc.ncep.noaa.gov/products/NMME/) (archive) | 00 | 0 | `anomaly`, `mean`, `mean-anomaly`, `grib-mean`, `grib-mean-anomaly`, `grib-member` |
| `cpc-gem5` | [NMME GEM 5 NEMO](https://www.cpc.ncep.noaa.gov/products/NMME/) (archive) | 00 | 0 | `anomaly`, `mean`, `mean-anomaly`, `climatology` |
| `cpc-gem52` | [NMME GEM 5.2 NEMO](https://www.cpc.ncep.noaa.gov/products/NMME/) | 00 | 0 | `forecast`, `anomaly`, `mean`, `mean-anomaly`, `climatology` |
| `cpc-gemnemo` | [NMME GEM NEMO](https://www.cpc.ncep.noaa.gov/products/NMME/) (archive) | 00 | 0 | `anomaly`, `mean`, `mean-anomaly`, `climatology` |
| `cpc-geos5v2` | [NMME NASA GEOS-5 v2](https://www.cpc.ncep.noaa.gov/products/NMME/) (archive) | 00 | 0 | `forecast`, `anomaly`, `mean`, `mean-anomaly`, `climatology` |
| `cpc-gfdl` | [NMME GFDL](https://www.cpc.ncep.noaa.gov/products/NMME/) (archive) | 00 | 0 | `anomaly`, `mean`, `mean-anomaly`, `grib-mean`, `grib-mean-anomaly`, `grib-member` |
| `cpc-nasa` | [NMME NASA](https://www.cpc.ncep.noaa.gov/products/NMME/) (archive) | 00 | 0 | `grib-mean`, `grib-mean-anomaly` |
| `cpc-ncar` | [NMME NCAR](https://www.cpc.ncep.noaa.gov/products/NMME/) (archive) | 00 | 0 | `grib-mean`, `grib-mean-anomaly` |
| `cpc-nmme` | [NMME North American Multi-Model Ensemble combined guidance](https://www.cpc.ncep.noaa.gov/products/NMME/) | 00 | 0 | `mean-anomaly`, `grib-mean-anomaly`, `monthly`, `seasonal`, `monthly-adjusted`, `seasonal-adjusted` |
| `cpc-spear` | [NMME GFDL SPEAR](https://www.cpc.ncep.noaa.gov/products/NMME/) (archive) | 00 | 0 | `anomaly`, `mean`, `mean-anomaly`, `climatology` |

## NOAA NSSL

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `href-members` | [HREF contributing forecasts, CONUS](https://data.nssl.noaa.gov/thredds/catalog/customConfig/FRDD/HREF.html) (archive) | Hourly | 0–60 / 1 h | `hiresw_conusarw`, `hiresw_conusfv3`, `hiresw_conusnssl`, `hrrr_ncep`, `nam_conusnest`, `hiresw_conusnmmb`, `fv3nest`, `fv3sar`, `hrrr_esrl` |
| `nssl-fv3` | [NSSL FV3 limited area](https://data.nssl.noaa.gov/thredds/catalog/customConfig/FRDD.html) (archive) | 00 | 0 | `fv3sar` |
| `nssl-mpas` | [NSSL MPAS](https://data.nssl.noaa.gov/thredds/catalog/customConfig/FRDD.html) (archive) | 00 06 12 18 | 0 | `mpasht2`, `mpasrn`, `mpasrn3`, `mpashn`, `mpasht`, `mpasrt` |
| `nssl-wrf` | [NSSL WRF](https://data.nssl.noaa.gov/thredds/catalog/customConfig/FRDD.html) (archive) | 00 06 | 0 | `wrf`, `3km`, `1km` |

## NOAA PSL

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `20cr-v2` | [Twentieth Century Reanalysis v2](https://psl.noaa.gov/data/gridded/reanalysis/) (archive) | 00 | 0 | `subdaily`, `daily`, `monthly`, `spread` |
| `20cr-v2c` | [Twentieth Century Reanalysis v2c](https://psl.noaa.gov/data/gridded/reanalysis/) (archive) | 00 | 0 | `subdaily`, `daily`, `monthly`, `spread` |
| `20cr-v3` | [Twentieth Century Reanalysis v3](https://psl.noaa.gov/data/gridded/reanalysis/) (archive) | 00 | 0 | `subdaily`, `daily`, `monthly`, `spread` |
| `godas` | [Global Ocean Data Assimilation System](https://psl.noaa.gov/data/gridded/data.godas.html) (archive) | 00 | 0 | `pentad` |
| `narr` | [North American Regional Reanalysis](https://psl.noaa.gov/data/gridded/reanalysis/) (archive) | 00 | 0 | `monolevel`, `pressure`, `subsurface`, `daily-monolevel`, `daily-pressure`, `daily-subsurface`, `monthly-monolevel`, `monthly-pressure`, `monthly-subsurface` |
| `ncep-r1` | [NCEP/NCAR Reanalysis 1](https://psl.noaa.gov/data/gridded/reanalysis/) (archive) | 00 | 0 | `surface`, `pressure`, `gaussian`, `spectral`, `tropopause`, `other-gauss`, `daily-surface`, `daily-pressure`, `daily-gaussian`, `daily-tropopause`, `daily-other-gauss` |
| `ncep-r2` | [NCEP/DOE Reanalysis 2](https://psl.noaa.gov/data/gridded/reanalysis/) (archive) | 00 | 0 | `surface`, `pressure`, `gaussian`, `spectral`, `daily-surface`, `daily-pressure`, `daily-gaussian` |

## NSF NCAR

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `cfsr` | [Climate Forecast System Reanalysis](https://gdex.ucar.edu/datasets/d093000/) (archive) | 00 | 0 | `pgbhnl`, `diabf06`, `flxf01`, `flxf02`, `flxf03`, `flxf04`, `flxf05`, `flxf06`, `flxl01`, `flxl02`, `flxl03`, `flxl04`, `flxl05`, `flxl06`, `ipvhnl`, `ipvlnl`, `ocnf01`, `ocnf02`, `ocnf03`, `ocnf04`, `ocnf05`, `ocnf06`, `ocnh01`, `ocnh02`, `ocnh03`, `ocnh04`, `ocnh05`, `ocnh06`, `ocnh09`, `pgbh01`, `pgbh02`, `pgbh03`, `pgbh04`, `pgbh05`, `pgbh06`, `pgbl01`, `pgbl03`, `pgbl05`, `pgbl06`, `pgblnl`, `splanl` |
| `cfsv2-gdex` | [Climate Forecast System v2 daily archives](https://gdex.ucar.edu/datasets/d094000/) (archive) | 00 | 0 | `pgrbanl`, `ipvgrbanl`, `ipvgrbf`, `ipvgrbh`, `ipvgrbl`, `ocngrbf`, `ocngrbh`, `ocngrbl`, `pgrbf`, `pgrbh`, `pgrbl`, `sfluxgrbf`, `sfluxgrbl`, `splgrbanl`, `splgrbf`, `splgrbl` |
| `core-gdex` | [NOAA Conventional Observation Reanalysis archive](https://gdex.ucar.edu/datasets/d090004/) (archive) | 00 03 06 09 12 15 18 21 | 0 | `3hour_pgb`, `3hour_flx`, `day_pgb`, `day_flx`, `month_pgb`, `month_flx` |
| `era5` | [ECMWF Reanalysis 5](https://registry.opendata.aws/nsf-ncar-era5/) (archive) | 00 | 0 | `sfc`, `pl` |
| `fnl` | [NCEP Final Operational Global Analysis](https://gdex.ucar.edu/datasets/d083002/) (archive) | 00 06 12 18 | 0 | `1p00` |
| `gdas-fnl` | [NCEP GDAS Final analysis and short forecasts](https://gdex.ucar.edu/datasets/d083003/) (archive) | 00 06 12 18 | 0–9 / 3 h | `0p25` |
| `gdas-sflux` | [NCEP GDAS Final surface flux archive](https://gdex.ucar.edu/datasets/d084004/) (archive) | 00 06 12 18 | 0–9 / 3 h | `0p25` |
| `gfs-gdex` | [GFS quarter-degree forecast archive](https://gdex.ucar.edu/datasets/d084001/) (archive) | 00 06 12 18 | 0–384 / 3 h | `0p25`, `0p25b` |
| `ifs-gdex` | [ECMWF IFS high-resolution analyses and forecasts](https://gdex.ucar.edu/datasets/d113001/) (archive) | 00 06 12 18 | 0 | `an.pl`, `an.sfc`, `fc.sfc`, `toga.fc.sfc` |

## PacIOOS

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `ncep-pac` | [NCEP Pacific Atmospheric Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 15–207 / 3 h | `tmp2m`, `prmslmsl`, `tmpsfc`, `pratesfc`, `dswrfsfc`, `dlwrfsfc`, `uswrfsfc`, `ulwrfsfc`, `rh2m`, `ugrd10m`, `vgrd10m` |
| `roms-guam` | [ROMS Guam Regional Ocean Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 0–144 / 3 h | `zeta`, `u`, `v`, `temp`, `salt` |
| `roms-hi` | [ROMS Hawaii Regional Ocean Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 0–168 / 3 h | `zeta`, `u`, `v`, `temp`, `salt` |
| `roms-kaneohe` | [ROMS Kaneohe Regional Ocean Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 0–72 / 1 h | `zeta`, `u`, `v`, `temp`, `salt` |
| `roms-oahu` | [ROMS Oahu Regional Ocean Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 0–168 / 3 h | `zeta`, `u`, `v`, `temp`, `salt` |
| `roms-samoa` | [ROMS Samoa Regional Ocean Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 0–168 / 3 h | `zeta`, `u`, `v`, `temp`, `salt` |
| `roms-south-shore` | [ROMS Oahu South Shore Regional Ocean Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 0–72 / 3 h | `zeta`, `u`, `v`, `temp`, `salt`, `turbidity` |
| `roms-waikiki` | [ROMS Waikiki Regional Ocean Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 0–72 / 1 h | `zeta`, `u`, `v`, `temp`, `salt`, `turbidity` |
| `roms-wpac` | [ROMS Western North Pacific Regional Ocean Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 0–168 / 3 h | `zeta`, `u`, `v`, `temp`, `salt` |
| `swan-apra` | [SWAN Apra Harbor Regional Wave Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 6–186 / 1 h | `shgt`, `mper`, `mdir`, `pper`, `pdir` |
| `swan-big-island` | [SWAN Big Island Regional Wave Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 6–186 / 1 h | `shgt`, `mper`, `mdir`, `pper`, `pdir` |
| `swan-guam` | [SWAN Guam Regional Wave Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 6–186 / 1 h | `shgt`, `mper`, `mdir`, `pper`, `pdir` |
| `swan-kauai` | [SWAN Kauai Regional Wave Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 6–186 / 1 h | `shgt`, `mper`, `mdir`, `pper`, `pdir` |
| `swan-manua` | [SWAN Manua Regional Wave Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 6–186 / 1 h | `shgt`, `mper`, `mdir`, `pper`, `pdir` |
| `swan-maui` | [SWAN Maui Regional Wave Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 6–186 / 1 h | `shgt`, `mper`, `mdir`, `pper`, `pdir` |
| `swan-oahu` | [SWAN Oahu Regional Wave Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 6–186 / 1 h | `shgt`, `mper`, `mdir`, `pper`, `pdir` |
| `swan-rota` | [SWAN Rota Regional Wave Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 6–186 / 1 h | `shgt`, `mper`, `mdir`, `pper`, `pdir` |
| `swan-saipan` | [SWAN Saipan Regional Wave Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 6–186 / 1 h | `shgt`, `mper`, `mdir`, `pper`, `pdir` |
| `swan-tutuila` | [SWAN Tutuila Regional Wave Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 6–185 / 1 h | `shgt`, `mper`, `mdir`, `pper`, `pdir` |
| `wrf-cnmi` | [WRF CNMI Regional Atmospheric Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 6–144 / 1 h | `Tair`, `Pair`, `Uwind`, `Vwind`, `Qair`, `rain`, `swrad`, `lwrad_down` |
| `wrf-guam` | [WRF Guam Regional Atmospheric Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 6–144 / 1 h | `Tair`, `Pair`, `Uwind`, `Vwind`, `Qair`, `rain`, `swrad`, `lwrad_down` |
| `wrf-hi` | [WRF Hawaii Regional Atmospheric Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 6–168 / 1 h | `Tair`, `Pair`, `Uwind`, `Vwind`, `Qair`, `rain`, `swrad`, `lwrad_down` |
| `wrf-maui-oahu` | [WRF Maui-Oahu Regional Atmospheric Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 6–168 / 1 h | `Tair`, `Pair`, `Uwind`, `Vwind`, `Qair`, `rain`, `swrad`, `lwrad_down` |
| `wrf-oahu` | [WRF Oahu Regional Atmospheric Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 6–72 / 1 h | `Tair`, `Pair`, `Uwind`, `Vwind`, `Qair`, `rain`, `swrad`, `lwrad_down` |
| `wrf-samoa` | [WRF Samoa Regional Atmospheric Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 6–168 / 1 h | `Tair`, `Pair`, `Uwind`, `Vwind`, `Qair`, `rain`, `swrad`, `lwrad_down` |
| `ww3-hawaii` | [WaveWatch III Hawaii Regional Wave Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 6–186 / 1 h | `Thgt`, `Tper`, `Tdir`, `shgt`, `sper`, `sdir`, `whgt`, `wper`, `wdir` |
| `ww3-mariana` | [WaveWatch III Mariana Regional Wave Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 6–186 / 1 h | `Thgt`, `Tper`, `Tdir`, `shgt`, `sper`, `sdir`, `whgt`, `wper`, `wdir` |
| `ww3-nwhi` | [WaveWatch III Northwestern Hawaiian Islands Regional Wave Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 6–186 / 1 h | `Thgt`, `Tper`, `Tdir`, `shgt`, `sper`, `sdir`, `whgt`, `wper`, `wdir` |
| `ww3-pacioos` | [WaveWatch III Global Wave Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 6–186 / 1 h | `Thgt`, `Tper`, `Tdir`, `shgt`, `sper`, `sdir`, `whgt`, `wper`, `wdir` |
| `ww3-samoa` | [WaveWatch III Samoa Regional Wave Model](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) | 00 | 6–186 / 1 h | `Thgt`, `Tper`, `Tdir`, `shgt`, `sper`, `sdir`, `whgt`, `wper`, `wdir` |

## SMN Argentina

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `wrf-ar` | [WRF Argentina 4 km](https://odp-aws-smn.github.io/documentation_wrf_det_en/) | 00 06 12 18 | 0–72 / 1 h | `01H`, `10M`, `24H` |

## SOCIB

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `sapo` | [Balearic Islands wave forecasts (SWAN)](https://thredds.socib.es/thredds/catalog/catalog.html) | 00 12 | 0 | `ib`, `mallorca`, `menorca`, `pitiuses` |
| `wmop` | [Western Mediterranean Ocean Prediction](https://thredds.socib.es/thredds/catalog/catalog.html) | 00 | 0 | `surface`, `3d` |

## US Navy

| ID | Name | UTC cycles | Lead hours | Products |
| --- | --- | --- | --- | --- |
| `fens-wave` | [Fleet Numerical Ensemble Wave](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 12 | 0–384 / 3 h | `global` |
| `navgem` | [Navy Global Environmental Model](https://www.nco.ncep.noaa.gov/pmb/products/) | 00 06 12 18 | 0–180 / 3 h | `global` |
| `navgem-godae` | [NAVGEM half-degree field archive](https://nrlgodae1.nrlmry.navy.mil/ftp/outgoing/fnmoc/models/navgem_0.5/) | 00 12 | 0–180 / 1 h | `2m`, `10m`, `19.5m`, `pressure`, `surface`, `msl`, `freezing`, `max-wind`, `tropopause`, `column`, `low-cloud`, `middle-cloud`, `high-cloud`, `visibility`, `toa` |
| `nogaps` | [Navy Operational Global Atmospheric Prediction](https://www.ncei.noaa.gov/data/navy-operational-atmostpheric-prediction-system/access) (archive) | 00 06 12 18 | 0 | `058_240`, `058_056`, `008_240`, `028_240`, `041_240`, `078_240`, `110_240` |

## Point time series

These identifiers are suggestions for the [Open-Meteo API](https://open-meteo.com/en/docs). Several identify blends, ensemble statistics or regions. The CLI accepts new provider identifiers as they become available. Each service has its own geographic coverage, variables and time limits. See [terms of use](https://open-meteo.com/en/terms).

Historical and single-run requests use forecast identifiers. Region and date determine which series have values.

### `--api forecast`

`best_match`, `bom_access_global`, `chmi_aladin_seamless`, `chmi_aladin_central_europe_2km`, `chmi_aladin_cz_1km`, `kma_seamless`, `kma_gdps`, `kma_ldps`, `ecmwf_ifs`, `ecmwf_ifs025`, `ecmwf_aifs025_single`, `cma_grapes_global`, `ncep_gfs_seamless`, `ncep_gfs_global`, `ncep_hrrr_conus`, `ncep_nbm_conus`, `ncep_nam_conus`, `ncep_rrfs_north_america`, `ncep_rrfs_conus`, `ncep_aigfs025`, `ncep_hgefs025_ensemble_mean`, `jma_seamless`, `jma_msm`, `jma_gsm`, `dwd_icon_seamless`, `dwd_icon_global`, `dwd_icon_global_native`, `dwd_aicon_global_native`, `dwd_icon_eu`, `dwd_icon_eu_native`, `dwd_icon_d2`, `dwd_icon_d2_native`, `dwd_icon_d2_ruc_native`, `cmc_gem_seamless`, `cmc_gem_gdps`, `cmc_gem_rdps`, `cmc_gem_hrdps`, `cmc_gem_hrdps_west`, `meteofrance_seamless`, `meteofrance_arpege_world`, `meteofrance_arpege_europe`, `meteofrance_arome_france`, `meteofrance_arome_france_hd`, `italia_meteo_arpae_icon_2i`, `metno_seamless`, `metno_nordic`, `knmi_seamless`, `knmi_harmonie_arome_europe`, `knmi_harmonie_arome_netherlands`, `dmi_seamless`, `dmi_harmonie_arome_europe`, `ukmo_seamless`, `ukmo_global_deterministic_10km`, `ukmo_uk_deterministic_2km`, `meteoswiss_icon_seamless`, `meteoswiss_icon_ch1`, `meteoswiss_icon_ch2`, `geosphere_seamless`, `geosphere_arome_austria`, `geosphere_claef_austria`

### `--api ensemble`

`dwd_icon_seamless_eps`, `dwd_icon_global_eps`, `dwd_icon_eu_eps`, `dwd_icon_d2_eps`, `ncep_gefs_seamless`, `ncep_gefs025`, `ncep_gefs05`, `ncep_aigefs025`, `ecmwf_ifs025_ensemble`, `ecmwf_aifs025_ensemble`, `cmc_gem_geps`, `dwd_icon_global_eps_native`, `dwd_icon_eu_eps_native`, `dwd_icon_d2_eps_native`, `ncep_rrfs_conus_ensemble`, `ecmwf_ifs_europe_ensemble`, `ecmwf_aifs_europe_ensemble`, `ukmo_global_ensemble_20km`, `ukmo_uk_ensemble_2km`, `meteoswiss_icon_ch1_ensemble`, `meteoswiss_icon_ch2_ensemble`

### `--api marine`

`best_match`, `meteofrance_wave`, `meteofrance_currents`, `ewam`, `gwam`, `ecmwf_wam`, `ecmwf_wam025`, `ncep_gfswave025`, `ncep_gfswave016`, `era5_ocean`

### `--api seasonal`

`ecmwf_seasonal_seamless`, `ecmwf_seas5`, `ecmwf_ec46`, `ecmwf_seasonal_ensemble_mean_seamless`, `ecmwf_seas5_ensemble_mean`, `ecmwf_ec46_ensemble_mean`

### `--api air-quality`

`auto`, `cams_global`, `cams_europe`

### `--api reanalysis`

`best_match`, `ecmwf_ifs`, `ecmwf_ifs_analysis_long_window`, `era5_seamless`, `era5`, `era5_land`, `era5_ensemble`, `cerra`
