//! PametnaKupnja API — Cloudflare Worker (Rust → wasm) nad D1 bazom.
//!
//!   GET  /api/meta                  lanci, datum cijena, broj recepata
//!   GET  /api/items                 katalog namirnica
//!   GET  /api/offers?item=1         sve ponude stavke po markama (usporedba)
//!   GET  /api/recipes?q=&limit=&offset=
//!   GET  /api/recipes/:slug         recept + sastojci mapirani na katalog
//!   POST /api/basket                {"items":[{"id":1,"qty":1}], "chains":["lidl",...]?}
//!
//! Sve ostale putanje poslužuju statički Next.js frontend (Workers Static Assets).

mod basket;
mod geo;

use serde::{Deserialize, Serialize};
use worker::*;

#[derive(Serialize, Deserialize)]
pub struct Item {
    pub id: i64,
    pub slug: String,
    pub name: String,
    pub category: String,
    pub unit: String,
    pub target: f64,
}

#[derive(Serialize, Deserialize)]
struct Chain {
    code: String,
    name: String,
    price_date: String,
    stores: i64,
    products: i64,
    items_covered: i64,
}

#[derive(Serialize, Deserialize)]
struct MetaRow {
    key: String,
    value: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct RecipeRow {
    slug: String,
    title: String,
    url: String,
    image: Option<String>,
    description: Option<String>,
    servings: Option<String>,
    total_time: Option<String>,
    n_items: i64,
    #[serde(default)]
    category: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct LineRow {
    pos: i64,
    line: String,
    item_id: Option<i64>,
    is_header: i64,
    item_name: Option<String>,
}

/// Jedna ponuda u usporedbi marki (/api/offers)
#[derive(Serialize, Deserialize)]
struct CompareRow {
    chain: String,
    chain_name: Option<String>,
    product_name: String,
    brand: Option<String>,
    brand_slug: Option<String>,
    brand_name: Option<String>,
    maker: Option<String>,
    brand_kind: Option<String>,
    ean: Option<String>,
    /// sličica u /p/<img>
    img: Option<String>,
    price: f64,
    cost: f64,
    size: Option<f64>,
    unit_price: Option<f64>,
    stores: i64,
    min_price: Option<f64>,
    max_price: Option<f64>,
}

#[derive(Deserialize)]
struct Count {
    n: i64,
}

fn json<T: Serialize>(v: &T, max_age: u32) -> Result<Response> {
    let mut r = Response::from_json(v)?;
    let h = r.headers_mut();
    h.set("Cache-Control", &format!("public, max-age={max_age}"))?;
    h.set("Access-Control-Allow-Origin", "*")?;
    Ok(r)
}

fn err(msg: &str, status: u16) -> Result<Response> {
    let mut r = Response::from_json(&serde_json::json!({ "error": msg }))?.with_status(status);
    r.headers_mut().set("Access-Control-Allow-Origin", "*")?;
    Ok(r)
}

/// Normalizacija upita za pretragu — isto kao u ingestu (bez dijakritika, mala slova).
pub fn fold(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'č' | 'ć' | 'Č' | 'Ć' => 'c',
            'š' | 'Š' => 's',
            'ž' | 'Ž' => 'z',
            'đ' | 'Đ' => 'd',
            c => c,
        })
        .flat_map(|c| c.to_lowercase())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Slika proizvoda po EAN-u s Open Food Facts — ništa se ne sprema u D1.
/// Odgovor (302 na sliku / 404) drži se samo u edge cacheu (Cache API, besplatno) i u pregledniku.
async fn product_image(ean: &str) -> Result<Response> {
    if !(8..=14).contains(&ean.len()) || !ean.bytes().all(|b| b.is_ascii_digit()) {
        return err("neispravan EAN", 400);
    }
    let key = format!("https://pk-img.internal/v2/{ean}");
    let cache = Cache::default();
    if let Some(r) = cache.get(key.as_str(), false).await? {
        return Ok(r);
    }
    let mut h = Headers::new();
    h.set("User-Agent", "PametnaKupnja/0.1 (kontakt: lidlcindric@gmail.com)")?;
    let mut init = RequestInit::new();
    init.with_headers(h);
    let url = format!("https://world.openfoodfacts.org/api/v2/product/{ean}?fields=image_front_small_url");
    let img = match Fetch::Request(Request::new_with_init(&url, &init)?).send().await {
        Ok(mut r) if r.status_code() == 200 => r
            .json::<serde_json::Value>()
            .await
            .ok()
            .and_then(|v| v["product"]["image_front_small_url"].as_str().map(String::from))
            .filter(|u| u.starts_with("https://images.openfoodfacts.org/")),
        Ok(r) if r.status_code() == 404 => None,
        _ => return err("izvor slika nedostupan", 503), // ne cacheiraj privremene greške
    };
    // Response::redirect ima nepromjenjiva zaglavlja -> odgovor slažemo sami
    let h = Headers::new();
    let mut resp = match img {
        Some(u) => {
            h.set("Location", &u)?;
            h.set("Cache-Control", "public, max-age=604800")?; // pronađena slika: 7 dana
            Response::empty()?.with_status(302).with_headers(h)
        }
        None => {
            h.set("Cache-Control", "public, max-age=259200")?; // nema slike: 3 dana (OFF se puni)
            Response::ok("nema slike")?.with_status(404).with_headers(h)
        }
    };
    cache.put(key.as_str(), resp.cloned()?).await?;
    Ok(resp)
}

#[event(fetch)]
async fn fetch(req: Request, env: Env, _ctx: Context) -> Result<Response> {
    if req.method() == Method::Options {
        let mut r = Response::empty()?;
        let h = r.headers_mut();
        h.set("Access-Control-Allow-Origin", "*")?;
        h.set("Access-Control-Allow-Methods", "GET, POST, OPTIONS")?;
        h.set("Access-Control-Allow-Headers", "Content-Type")?;
        return Ok(r);
    }
    Router::new()
        .get_async("/api/meta", |_, ctx| async move { meta(&ctx.env).await })
        .get_async("/api/items", |_, ctx| async move { items(&ctx.env).await })
        .get_async("/api/offers", |req, ctx| async move { offers(&req, &ctx.env).await })
        .get_async("/api/recipes", |req, ctx| async move { recipes(&req, &ctx.env).await })
        .get_async("/api/recipes/:slug", |_, ctx| async move {
            let slug = ctx.param("slug").cloned().unwrap_or_default();
            recipe(&ctx.env, &slug).await
        })
        .post_async("/api/basket", |mut req, ctx| async move {
            let body: basket::BasketReq = match req.json().await {
                Ok(b) => b,
                Err(_) => return err("neispravan JSON", 400),
            };
            match basket::compute(&ctx.env.d1("DB")?, body).await {
                Ok(r) => json(&r, 0),
                Err(e) => err(&e.to_string(), 400),
            }
        })
        .get_async("/api/stores", |req, ctx| async move {
            // GET /api/stores?lat=..&lon=..&radius=5
            let url = req.url()?;
            let p: std::collections::HashMap<String, String> = url.query_pairs().into_owned().collect();
            let f = |k: &str| p.get(k).and_then(|v| v.parse::<f64>().ok());
            let (Some(lat), Some(lon)) = (f("lat"), f("lon")) else { return err("lat i lon su obavezni", 400) };
            if !geo::valid(lat, lon) {
                return err("neispravne koordinate", 400);
            }
            let r = f("radius").unwrap_or(5.0).clamp(0.5, 50.0);
            let st = geo::nearby(&ctx.env.d1("DB")?, lat, lon, r).await?;
            json(&serde_json::json!({ "radius_km": r, "stores": st }), 300)
        })
        .get_async("/api/places", |req, ctx| async move {
            // GET /api/places?q=rije — rezerva kad GPS ne radi: korisnik upiše mjesto
            let url = req.url()?;
            let p: std::collections::HashMap<String, String> = url.query_pairs().into_owned().collect();
            let q = p.get("q").map(String::as_str).unwrap_or("").trim();
            if q.chars().count() < 2 {
                return err("upiši barem dva znaka", 400);
            }
            let pl = geo::places(&ctx.env.d1("DB")?, q).await?;
            json(&serde_json::json!({ "places": pl }), 86400)
        })
        .get_async("/api/img/:ean", |_, ctx| async move {
            let ean = ctx.param("ean").cloned().unwrap_or_default();
            product_image(&ean).await
        })
        .get("/api/health", |_, _| json(&serde_json::json!({"ok": true}), 0))
        .or_else_any_method_async("/api/*rest", |_, _| async { err("nepoznata ruta", 404) })
        .or_else_any_method_async("/*rest", |req, ctx| async move {
            // statički frontend
            let assets = ctx.env.assets("ASSETS")?;
            assets.fetch_request(req).await
        })
        .run(req, env)
        .await
}

async fn meta(env: &Env) -> Result<Response> {
    let db = env.d1("DB")?;
    let chains: Vec<Chain> = db
        .prepare("SELECT * FROM chains ORDER BY items_covered DESC, stores DESC")
        .all()
        .await?
        .results()?;
    let meta: Vec<MetaRow> = db.prepare("SELECT key, value FROM meta").all().await?.results()?;
    let n: Option<Count> = db.prepare("SELECT COUNT(*) AS n FROM recipes").first(None).await?;
    let mut m = serde_json::Map::new();
    for r in meta {
        m.insert(r.key, r.value.into());
    }
    json(
        &serde_json::json!({ "chains": chains, "meta": m, "recipes": n.map(|c| c.n).unwrap_or(0) }),
        300,
    )
}

async fn items(env: &Env) -> Result<Response> {
    let db = env.d1("DB")?;
    let items: Vec<Item> = db.prepare("SELECT * FROM items ORDER BY id").all().await?.results()?;
    json(&items, 300)
}

/// Sve zadržane ponude jedne namirnice, grupirane po marki i proizvođaču.
/// Poredak: cijena po jedinici (€/kg, €/l) pa cijena pakiranja.
async fn offers(req: &Request, env: &Env) -> Result<Response> {
    let url = req.url()?;
    let p: std::collections::HashMap<String, String> = url.query_pairs().into_owned().collect();
    let Some(item) = p.get("item").and_then(|v| v.parse::<i64>().ok()) else {
        return err("item je obavezan", 400);
    };
    let db = env.d1("DB")?;
    let it: Option<Item> = db
        .prepare("SELECT * FROM items WHERE id = ?")
        .bind(&[(item as f64).into()])?
        .first(None)
        .await?;
    let Some(it) = it else { return err("namirnica nije pronađena", 404) };
    let rows: Vec<CompareRow> = db
        .prepare(
            "SELECT o.chain, c.name AS chain_name, o.product_name, o.brand, o.brand_slug,
                    b.name AS brand_name, b.maker, b.kind AS brand_kind, o.ean, o.img, o.price, o.cost,
                    o.size, o.unit_price, o.stores, o.min_price, o.max_price
             FROM offers o
             LEFT JOIN brands b ON b.slug = o.brand_slug
             LEFT JOIN chains c ON c.code = o.chain
             WHERE o.item_id = ?
             ORDER BY o.unit_price IS NULL, o.unit_price, o.cost",
        )
        .bind(&[(item as f64).into()])?
        .all()
        .await?
        .results()?;
    // sažetak po marki: najjeftinija ponuda, raspon i u koliko je lanaca
    let mut brands: std::collections::BTreeMap<String, serde_json::Value> = Default::default();
    for r in &rows {
        let slug = r.brand_slug.clone().unwrap_or_else(|| "~".into());
        let e = brands.entry(slug.clone()).or_insert_with(|| {
            serde_json::json!({
                "slug": if slug == "~" { serde_json::Value::Null } else { slug.clone().into() },
                "name": r.brand_name.clone().unwrap_or_else(|| "Bez marke".into()),
                "maker": r.maker.clone(),
                "kind": r.brand_kind.clone(),
                "offers": 0,
                "chains": Vec::<String>::new(),
                "min_cost": f64::MAX,
                "max_cost": 0.0,
                "min_unit_price": serde_json::Value::Null,
            })
        });
        e["offers"] = (e["offers"].as_i64().unwrap_or(0) + 1).into();
        let ch = e["chains"].as_array_mut().unwrap();
        if !ch.iter().any(|v| v.as_str() == Some(&r.chain)) {
            ch.push(r.chain.clone().into());
        }
        if r.cost < e["min_cost"].as_f64().unwrap_or(f64::MAX) {
            e["min_cost"] = r.cost.into();
        }
        if r.cost > e["max_cost"].as_f64().unwrap_or(0.0) {
            e["max_cost"] = r.cost.into();
        }
        if let Some(u) = r.unit_price {
            let cur = e["min_unit_price"].as_f64();
            if cur.is_none_or(|c| u < c) {
                e["min_unit_price"] = u.into();
            }
        }
    }
    let mut brands: Vec<serde_json::Value> = brands.into_values().collect();
    brands.sort_by(|a, b| {
        a["min_cost"]
            .as_f64()
            .unwrap_or(f64::MAX)
            .partial_cmp(&b["min_cost"].as_f64().unwrap_or(f64::MAX))
            .unwrap()
    });
    json(&serde_json::json!({ "item": it, "brands": brands, "offers": rows }), 300)
}

async fn recipes(req: &Request, env: &Env) -> Result<Response> {
    let url = req.url()?;
    let mut q = String::new();
    let mut limit = 24i64;
    let mut offset = 0i64;
    let mut item: Option<i64> = None;
    let mut cat: Option<String> = None;
    for (k, v) in url.query_pairs() {
        match k.as_ref() {
            "q" => q = fold(&v),
            "cat" if ["juhe", "predjela", "glavna", "deserti"].contains(&v.as_ref()) => cat = Some(v.into_owned()),
            "limit" => limit = v.parse().unwrap_or(24).clamp(1, 60),
            "offset" => offset = v.parse().unwrap_or(0).max(0),
            "item" => item = v.parse().ok(),
            _ => {}
        }
    }
    let db = env.d1("DB")?;
    let mut sql = String::from(
        "SELECT slug, title, url, image, description, servings, total_time, n_items, category FROM recipes r WHERE n_items > 0",
    );
    let mut binds: Vec<wasm_bindgen::JsValue> = Vec::new();
    if let Some(c) = cat {
        sql.push_str(" AND category = ?");
        binds.push(c.into());
    }
    for w in q.split(' ').filter(|w| w.len() >= 2).take(5) {
        // grubo korjenovanje: "pileca prsa" mora naći "pileća prsa"/"pilećih prsa", "tikvice" -> "tikvica"
        let n = w.chars().count();
        let stem: String = w.chars().take(if n >= 6 { n - 2 } else if n == 5 { 4 } else { n }).collect();
        sql.push_str(" AND search LIKE ?");
        binds.push(format!("%{stem}%").into());
    }
    if let Some(i) = item {
        sql.push_str(" AND EXISTS (SELECT 1 FROM recipe_lines l WHERE l.recipe_slug = r.slug AND l.item_id = ?)");
        binds.push((i as f64).into());
    }
    sql.push_str(" ORDER BY published DESC, slug LIMIT ? OFFSET ?");
    binds.push((limit as f64).into());
    binds.push((offset as f64).into());
    let rows: Vec<RecipeRow> = db.prepare(&sql).bind(&binds)?.all().await?.results()?;
    json(&rows, 300)
}

async fn recipe(env: &Env, slug: &str) -> Result<Response> {
    let db = env.d1("DB")?;
    let r: Option<RecipeRow> = db
        .prepare("SELECT slug, title, url, image, description, servings, total_time, n_items FROM recipes WHERE slug = ?")
        .bind(&[slug.into()])?
        .first(None)
        .await?;
    let Some(r) = r else { return err("recept nije pronađen", 404) };
    let lines: Vec<LineRow> = db
        .prepare(
            "SELECT l.pos, l.line, l.item_id, l.is_header, i.name AS item_name
             FROM recipe_lines l LEFT JOIN items i ON i.id = l.item_id
             WHERE l.recipe_slug = ? ORDER BY l.pos",
        )
        .bind(&[slug.into()])?
        .all()
        .await?
        .results()?;
    json(&serde_json::json!({ "recipe": r, "lines": lines }), 300)
}
