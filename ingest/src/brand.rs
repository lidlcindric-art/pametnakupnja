//! Marka i proizvođač: čišćenje polja `brand` iz cjenika + rječnik `catalog/brendovi.toml`.
//!
//! Lanci marku pišu kako im se svidi ("DUKAT D.D. ZAGREB", "VINDIJA-Z'BREGOV",
//! "DUKAT - mliječno"), a šest lanaca je uopće ne objavljuje. Ovdje se iz tog
//! niza (ili iz naziva proizvoda) izvlači kanonska marka i njezin proizvođač,
//! da bi se iste marke iz različitih lanaca mogle usporediti.

use crate::norm::fold;
use anyhow::{Context, Result};
use regex::Regex;
use serde::Deserialize;

#[derive(Deserialize)]
struct RawFile {
    ignore: Option<String>,
    brand: Vec<RawBrand>,
}

#[derive(Deserialize)]
struct RawBrand {
    slug: String,
    name: String,
    maker: Option<String>,
    kind: Option<String>,
    #[serde(rename = "match")]
    pat: String,
    in_name: Option<bool>,
}

struct Entry {
    slug: String,
    name: String,
    maker: String,
    kind: String,
    re: Regex,
    in_name: bool,
    /// Naziv firme/lanca u polju marke (npr. "NARODNI TRGOVAČKI LANAC d.o.o.") —
    /// stvarna marka je tada često samo u nazivu proizvoda.
    company: bool,
}

/// Kanonska marka proizvoda.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Brand {
    pub slug: String,
    pub name: String,
    /// Proizvođač — nadređena grupa za filtriranje (Vindija za 'Z bregov).
    pub maker: String,
    /// "robna", "trgovacka" (vlastita marka lanca) ili "ljubimci" (izbacuje se iz kataloga).
    pub kind: String,
    /// true = marka nije bila u cjeniku, izvučena je iz naziva proizvoda.
    pub from_name: bool,
}

pub struct Brands {
    entries: Vec<Entry>,
    ignore: Regex,
}

/// Pravni oblici i gradovi/pogoni koji se vuku uz naziv marke.
const LEGAL: &str = r"(?:d\.? ?o\.? ?o\.?|d\.? ?d\.?|j\.? ?d\.? ?o\.? ?o\.?|k\.? ?d\.?|s\.? ?p\.? ?a\.?|gmbh|b\.? ?v\.?|s\.? ?r\.? ?l\.?|ltd|inc|sas|kft|a\.? ?s\.?|dionicko drustvo|dioni[a-z]*)";
const NOISE: &str = r"(?:robna marka|trgovacka marka|vlastita marka|mlijecna industrija|mlijecna ind\.?|mljecna industrija|fermented products|koka poultry|dairy and fat|ukupno bez gaude|mlijecno|charcuterie|bake off|reg\.? ?i ?cent\.? ?pek\.?|reg\.? ?pek\.?|pekarska industrija|pekarstvo|neto neto|prehrana|neprehrana|konzervirano|smrznuto|svjeze meso|voce i povrce|sokovi|gastro|skladiste|uvoz|unos|izvoz|hrvatska|zagreb|koprivnica|vrbovec|petrinja|cakovec|dugopolje|rijeka|opatija|foods?|group|trade|commerce|international|promet|company|ptuj)";

fn title_case(s: &str) -> String {
    s.split(' ')
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Prikazni naziv: zadrži izvorne riječi (s dijakritikom) koje su preživjele čišćenje,
/// a VERZALNE nazive iz cjenika pretvori u normalan zapis.
fn display_name(raw: &str, cleaned: &str) -> String {
    let keep: Vec<&str> = cleaned.split(' ').collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0usize;
    for tok in raw.split_whitespace() {
        let f = fold(tok);
        let f = f.trim_matches(|c: char| !c.is_alphanumeric());
        if i < keep.len() && !f.is_empty() && f == keep[i] {
            out.push(tok.trim_matches(|c: char| ",;:".contains(c)).to_string());
            i += 1;
        }
    }
    let s = if out.is_empty() { cleaned.to_string() } else { out.join(" ") };
    if s.chars().filter(|c| c.is_alphabetic()).all(char::is_uppercase) {
        title_case(&s.to_lowercase())
    } else {
        s
    }
}

fn slugify(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

/// Regex s granicama riječi koji mjeri duljinu samog naziva marke (grupa 1).
fn bounded(pat: &str) -> Result<Regex> {
    Regex::new(&format!(r"(?:^|[^0-9a-z])({pat})(?:[^0-9a-z]|$)")).with_context(|| pat.to_string())
}

impl Brands {
    pub fn load(path: &str) -> Result<Self> {
        let txt = std::fs::read_to_string(path).with_context(|| format!("čitam {path}"))?;
        let raw: RawFile = toml::from_str(&txt).with_context(|| format!("parsiram {path}"))?;
        let mut entries = Vec::with_capacity(raw.brand.len());
        for b in raw.brand {
            let in_name = b.in_name.unwrap_or(true);
            let kind = b.kind.clone().unwrap_or_else(|| "robna".into());
            entries.push(Entry {
                re: bounded(&b.pat)?,
                company: !in_name && kind == "trgovacka",
                in_name,
                maker: b.maker.unwrap_or_else(|| b.name.clone()),
                kind: b.kind.unwrap_or_else(|| "robna".into()),
                slug: b.slug,
                name: b.name,
            });
        }
        let ignore = Regex::new(raw.ignore.as_deref().unwrap_or("$^"))?;
        Ok(Self { entries, ignore })
    }

    /// "DUKAT D.D. ZAGREB - MLIJEČNO" → "dukat"
    pub fn clean(&self, raw: &str) -> String {
        let s = fold(raw).replace(['\'', '`', '´', '*'], "");
        let s = Regex::new(&format!(r"(?:^|[^0-9a-z]){LEGAL}(?:[^0-9a-z]|$)"))
            .unwrap()
            .replace_all(&s, " ")
            .to_string();
        let s = Regex::new(&format!(r"(?:^|[^0-9a-z]){NOISE}(?:[^0-9a-z]|$)"))
            .unwrap()
            .replace_all(&s, " ")
            .to_string();
        let s = s.replace(['(', ')', '[', ']', '"'], " ");
        let s = s.trim().trim_matches(|c: char| ".,;:+&/|-".contains(c));
        s.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// Najduže podudaranje iz rječnika; kod jednake duljine pobjeđuje unos
    /// koji je prvi u datoteci (podmarke su iznad matične marke).
    fn lookup(&self, text: &str, in_name: bool) -> Option<Brand> {
        self.lookup_entry(text, in_name).map(|(b, _)| b)
    }

    fn lookup_entry(&self, text: &str, in_name: bool) -> Option<(Brand, bool)> {
        let mut best: Option<(usize, &Entry)> = None;
        for e in &self.entries {
            if in_name && !e.in_name {
                continue;
            }
            if let Some(m) = e.re.captures(text).and_then(|c| c.get(1)) {
                let len = m.as_str().len();
                if best.is_none_or(|(bl, _)| len > bl) {
                    best = Some((len, e));
                }
            }
        }
        best.map(|(_, e)| {
            (
                Brand {
                    slug: e.slug.clone(),
                    name: e.name.clone(),
                    maker: e.maker.clone(),
                    kind: e.kind.clone(),
                    from_name: in_name,
                },
                e.company,
            )
        })
    }

    /// Marka za proizvod: prvo polje `brand` iz cjenika, pa naziv proizvoda.
    /// `fname` mora biti već normaliziran (`norm::fold`).
    pub fn resolve(&self, raw_brand: &str, fname: &str) -> Option<Brand> {
        let c = self.clean(raw_brand);
        if !c.is_empty() && !self.ignore.is_match(&c) {
            if let Some((b, company)) = self.lookup_entry(&c, false) {
                // ime firme/lanca u polju marke: pravu marku tražimo u nazivu proizvoda
                if company {
                    if let Some(n) = self.lookup(fname, true).filter(|n| n.kind == "robna") {
                        return Some(n);
                    }
                }
                return Some(b);
            }
            // nema je u rječniku, ali izgleda kao marka — nek bude marka sama za sebe
            let words = c.split(' ').count();
            if c.len() >= 2 && c.len() <= 40 && words <= 4 && c.chars().any(|ch| ch.is_alphabetic()) {
                let name = display_name(raw_brand, &c);
                return Some(Brand {
                    slug: slugify(&c),
                    maker: name.clone(),
                    name,
                    kind: "robna".into(),
                    from_name: false,
                });
            }
        }
        self.lookup(fname, true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brands() -> Brands {
        Brands::load("../catalog/brendovi.toml").or_else(|_| Brands::load("catalog/brendovi.toml")).unwrap()
    }

    #[test]
    fn cisti_pravne_oblike_i_pogone() {
        let b = brands();
        assert_eq!(b.clean("DUKAT D.D. ZAGREB"), "dukat");
        assert_eq!(b.clean("DUKAT - MLIJEČNO"), "dukat");
        assert_eq!(b.clean("Vindija fermented products"), "vindija");
        assert_eq!(b.clean("DUKAT MLJEČNA INDUSTRIJA DIONIČKO DRUŠTVO"), "dukat");
    }

    #[test]
    fn podmarka_pobjeduje_maticnu() {
        let b = brands();
        let r = b.resolve("VINDIJA-Z'BREGOV", "").unwrap();
        assert_eq!((r.slug.as_str(), r.maker.as_str()), ("z-bregov", "Vindija"));
        let r = b.resolve("DUKAT-PRESIDENT", "").unwrap();
        assert_eq!((r.slug.as_str(), r.maker.as_str()), ("president", "Lactalis"));
        let r = b.resolve("dukat", "").unwrap();
        assert_eq!(r.maker, "Dukat");
    }

    #[test]
    fn iz_naziva_kad_marke_nema() {
        let b = brands();
        let r = b.resolve("", &fold("Mlijeko Z BREGOV 2,8% 1L")).unwrap();
        assert_eq!(r.slug, "z-bregov");
        assert!(r.from_name);
        // distributer se ignorira i marka se traži u nazivu
        let r = b.resolve("AWT INTERNATIONAL d.o.o.", &fold("Meggle maslac 250g")).unwrap();
        assert_eq!(r.slug, "meggle");
    }

    #[test]
    fn nepoznata_marka_ostaje_svoja() {
        let b = brands();
        let r = b.resolve("Mesnica Škokić", "").unwrap();
        assert_eq!(r.slug, "mesnica-skokic");
        assert_eq!(r.name, "Mesnica Škokić");
        assert!(b.resolve("#", "nepoznato").is_none());
    }

    #[test]
    fn zadrzava_dijakritiku_u_nepoznatoj_marki() {
        let b = brands();
        assert_eq!(b.resolve("OPG ZELENI VRT d.o.o.", "").unwrap().name, "Opg Zeleni Vrt");
        assert_eq!(b.resolve("Naše mlijeko", "").unwrap().name, "Naše mlijeko");
    }

    #[test]
    fn ime_lanca_u_polju_marke_ne_prekriva_pravu_marku() {
        let b = brands();
        // cjenik lanca Gavranović: marka = "NARODNI TRGOVAČKI LANAC d.o.o.", a proizvod je Mia Mill (Belje)
        let r = b.resolve("NARODNI TRGOVAČKI LANAC d.o.o.", &fold("MLIJEKO MIA MILL 2,5% 1L")).unwrap();
        assert_eq!((r.slug.as_str(), r.maker.as_str()), ("mia-mill", "Belje"));
        // vlastita marka lanca ostaje vlastita marka
        let r = b.resolve("NARODNI TRGOVAČKI LANAC d.o.o.", &fold("NTL MLIJEKO 2,8% 1L")).unwrap();
        assert_eq!(r.slug, "ntl");
    }

    #[test]
    fn trgovacke_marke_nose_lanac() {
        let b = brands();
        let r = b.resolve("K-CLASSIC", "").unwrap();
        assert_eq!((r.kind.as_str(), r.maker.as_str()), ("trgovacka", "Kaufland"));
        // generički nazivi se ne traže u nazivu proizvoda
        assert!(b.resolve("", &fold("Sir za pizzu spar 500g")).is_none());
    }
}
