"use client";
import { useEffect, useMemo, useState } from "react";
import { api, eur, sizeOf, type Item, type OffersResp, type OfferRow } from "@/lib/api";

type Sort = "unit" | "cost" | "price";
const SORTS: { id: Sort; label: string }[] = [
  { id: "unit", label: "€/kg · €/l" },
  { id: "cost", label: "za traženu količinu" },
  { id: "price", label: "cijena pakiranja" },
];

/** 1 proizvođač · 2 proizvođača · 5 proizvođača */
const plural = (n: number, one: string, few: string, many: string) => {
  const d = n % 10, dd = n % 100;
  return `${n} ${d === 1 && dd !== 11 ? one : d >= 2 && d <= 4 && (dd < 12 || dd > 14) ? few : many}`;
};

const key = (o: OfferRow) => o.brand_slug ?? "~";
const val = (o: OfferRow, s: Sort) => (s === "unit" ? (o.unit_price ?? Infinity) : s === "cost" ? o.cost : o.price);

/** Usporedba svih ponuda jedne namirnice po marki i proizvođaču. */
export default function Compare({ item, close, add, inBasket }: {
  item: Item; close: () => void; add: (id: number) => void; inBasket: boolean;
}) {
  const [d, setD] = useState<OffersResp | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [sort, setSort] = useState<Sort>("unit");
  const [makers, setMakers] = useState<string[]>([]);
  const [brands, setBrands] = useState<string[]>([]);
  const [kind, setKind] = useState<"" | "robna" | "trgovacka">("");

  useEffect(() => {
    setD(null); setErr(null); setMakers([]); setBrands([]);
    api.offers(item.id).then(setD).catch((e) => setErr(String(e.message ?? e)));
  }, [item.id]);

  useEffect(() => {
    const esc = (e: KeyboardEvent) => e.key === "Escape" && close();
    document.addEventListener("keydown", esc);
    return () => document.removeEventListener("keydown", esc);
  }, [close]);

  const makerList = useMemo(() => {
    const m = new Map<string, number>();
    for (const b of d?.brands ?? []) if (b.maker) m.set(b.maker, (m.get(b.maker) ?? 0) + b.offers);
    return [...m.entries()].sort((a, b) => b[1] - a[1]);
  }, [d]);

  const brandList = useMemo(
    () => (d?.brands ?? []).filter((b) => (!kind || b.kind === kind) && (!makers.length || (b.maker && makers.includes(b.maker)))),
    [d, kind, makers],
  );

  // ponude → grupe po marki, grupe i redovi sortirani istom mjerom
  const groups = useMemo(() => {
    const picked = new Set(brands.length ? brands : brandList.map((b) => b.slug ?? "~"));
    const by = new Map<string, OfferRow[]>();
    for (const o of d?.offers ?? []) {
      if (!picked.has(key(o))) continue;
      by.set(key(o), [...(by.get(key(o)) ?? []), o]);
    }
    return [...by.entries()]
      .map(([k, rows]) => {
        rows.sort((a, b) => val(a, sort) - val(b, sort));
        const s = d?.brands.find((b) => (b.slug ?? "~") === k);
        return { k, rows, name: s?.name ?? rows[0].product_name, maker: s?.maker, kind: s?.kind, best: val(rows[0], sort) };
      })
      .sort((a, b) => a.best - b.best);
  }, [d, brands, brandList, sort]);

  const toggle = (arr: string[], set: (v: string[]) => void, v: string) =>
    set(arr.includes(v) ? arr.filter((x) => x !== v) : [...arr, v]);

  const unit = item.unit === "kom" ? "€/kom" : "€/kg · €/l";
  const nOffers = groups.reduce((n, g) => n + g.rows.length, 0);

  return (
    <div className="cook cmp" role="dialog" aria-label={`Usporedba marki: ${item.name}`}>
      <div className="cook-h">
        <button className="cook-x" onClick={close} aria-label="Zatvori">✕</button>
        <span className="grow">
          <b>{item.name}</b>
          <small className="muted">
            {d
              ? `${plural(d.brands.length, "marka", "marke", "marki")} · ${plural(makerList.length, "proizvođač", "proizvođača", "proizvođača")} · ${plural(d.offers.length, "ponuda", "ponude", "ponuda")}`
              : "učitavam…"}
          </small>
        </span>
        <button className={"btn sm" + (inBasket ? "" : " primary")} onClick={() => add(item.id)} disabled={inBasket}>
          {inBasket ? "✓ u košarici" : "+ u košaricu"}
        </button>
      </div>

      <div className="cook-body">
        {err && <div className="alert error">Ne mogu učitati ponude: {err}</div>}
        {!d && !err && <>{[0, 1, 2, 3].map((i) => <div key={i} className="card skel row" />)}</>}

        {d && (
          <>
            <div className="cmp-sort">
              <span className="muted small">Sortiraj po</span>
              <div className="wrapchips">
                {SORTS.map((s) => (
                  <button key={s.id} className={"pill" + (sort === s.id ? " on" : "")} onClick={() => setSort(s.id)}>
                    {s.id === "unit" ? unit : s.label}
                  </button>
                ))}
              </div>
            </div>

            <details className="card filt" open>
              <summary>
                <span>🏭 Proizvođač i marka</span>
                <span className="muted small">
                  {brands.length ? plural(brands.length, "marka", "marke", "marki")
                    : makers.length ? plural(makers.length, "proizvođač", "proizvođača", "proizvođača")
                    : "sve"}
                </span>
              </summary>
              <div className="wrapchips">
                <button className={"pill" + (!kind ? " on" : "")} onClick={() => setKind("")}>Sve marke</button>
                <button className={"pill" + (kind === "robna" ? " on" : "")} onClick={() => setKind("robna")}>Robne</button>
                <button className={"pill" + (kind === "trgovacka" ? " on" : "")} onClick={() => setKind("trgovacka")}>Trgovačke</button>
              </div>
              <div className="chiprow">
                <span className="muted xs lbl">Proizvođač</span>
                <div className="wrapchips">
                {makerList.map(([m, n]) => (
                  <button key={m} className={"pill" + (makers.includes(m) ? " on" : "")} onClick={() => { toggle(makers, setMakers, m); setBrands([]); }}>
                    {m} <span className="cnt">{n}</span>
                  </button>
                ))}
                </div>
              </div>
              <div className="chiprow">
                <span className="muted xs lbl">Marka</span>
                <div className="wrapchips">
                {brandList.map((b) => (
                  <button key={b.slug ?? "~"} className={"pill" + (brands.includes(b.slug ?? "~") ? " on" : "")}
                    onClick={() => toggle(brands, setBrands, b.slug ?? "~")}>
                    {b.name}{b.kind === "trgovacka" ? " 🏪" : ""}
                  </button>
                ))}
                </div>
              </div>
              {(makers.length > 0 || brands.length > 0 || kind) && (
                <button className="link" onClick={() => { setMakers([]); setBrands([]); setKind(""); }}>Poništi filtre</button>
              )}
            </details>

            {!groups.length && <div className="empty sm"><span>🤷</span><p>Nema ponuda za odabrane filtre.</p></div>}

            {groups.map((g, i) => (
              <div key={g.k} className="card cmp-b">
                <div className="cmp-bh">
                  <span className={"pos" + (i === 0 ? " gold" : "")}>{i + 1}</span>
                  <span className="grow">
                    <b>{g.name}</b>
                    <span className="muted small">
                      {g.maker && g.maker !== g.name ? g.maker : g.kind === "trgovacka" ? "trgovačka marka" : "—"}
                      {g.kind === "trgovacka" ? " 🏪" : ""} · {plural(g.rows.length, "ponuda", "ponude", "ponuda")}
                    </span>
                  </span>
                  <span className="r">
                    <b className="total">{Number.isFinite(g.best) ? eur(g.best) : "—"}</b>
                    <span className="muted xs">{sort === "unit" ? unit : sort === "cost" ? "za traženu kol." : "pakiranje"}</span>
                  </span>
                </div>
                <ul className="cmp-o">
                  {g.rows.map((o) => (
                    <li key={o.chain + o.product_name}>
                      <span className="tag">{o.chain_name ?? o.chain}</span>
                      <span className="grow">
                        {o.product_name}
                        <span className="muted xs">
                          {sizeOf(o.size, item.unit)}
                          {o.unit_price != null ? ` · ${eur(o.unit_price)}/${item.unit === "kom" ? "kom" : "kg·l"}` : ""}
                          {o.min_price != null && o.max_price != null && o.max_price - o.min_price > 0.009
                            ? ` · ${eur(o.min_price)}–${eur(o.max_price)} po poslovnici` : ""}
                        </span>
                      </span>
                      <span className="r">
                        <b>{eur(o.price)}</b>
                        <span className="muted xs">{eur(o.cost)} za {item.target} {item.unit}</span>
                      </span>
                    </li>
                  ))}
                </ul>
              </div>
            ))}

            <p className="muted xs fine">
              Prikazano {nOffers} od {d.offers.length} ponuda. Marka i proizvođač izvedeni su iz polja marke u
              javnim cjenicima (rječnik <code>catalog/brendovi.toml</code>); „🏪“ označava trgovačku marku lanca.
              Cijena je medijan po poslovnicama lanca.
            </p>
          </>
        )}
      </div>
    </div>
  );
}
