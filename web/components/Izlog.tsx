"use client";
import { useEffect, useRef, useState } from "react";
import { api, eur, sizeOf, type Item, type OfferRow, type OffersResp } from "@/lib/api";
import { catEmoji } from "@/lib/ui";

/** Netflix-stil izlog: vodoravni red kartica stvarnih proizvoda za jednu namirnicu.
 *  Učitava se lijeno (IntersectionObserver) — red se dovuče tek kad dođe u vidno polje. */
const MAX = 24; // koliko kartica u redu (ostatak je u "sve ponude")

export default function Izlog({
  item, locked, lock, unlock, skipped, skip, unskip, inBasket, compare,
}: {
  item: Item;
  /** zaključane marke (brands.slug) za ovu namirnicu */
  locked: string[];
  lock: (id: number, slug: string, label: string) => void;
  unlock: (id: number, slug: string) => void;
  /** marke koje korisnik ne želi kupovati */
  skipped: string[];
  skip: (id: number, slug: string, label: string) => void;
  unskip: (id: number, slug: string) => void;
  inBasket: boolean;
  compare: (i: Item) => void;
}) {
  const [data, setData] = useState<OffersResp | null>(null);
  const [err, setErr] = useState(false);
  const [vidljiv, setVidljiv] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const red = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const el = box.current;
    if (!el || vidljiv) return;
    // IO javi prvo stanje odmah pri promatranju — dok se raspored još nije složio to zna
    // biti "vidljivo" za desetine redova, pa dodatno provjeravamo stvarni položaj.
    const io = new IntersectionObserver(
      (es) => {
        const blizu = es.some(
          (e) => e.isIntersecting && e.boundingClientRect.top < window.innerHeight + 300,
        );
        if (blizu) setVidljiv(true);
      },
      { rootMargin: "300px 0px" },
    );
    io.observe(el);
    return () => io.disconnect();
  }, [vidljiv]);

  useEffect(() => {
    if (!vidljiv || data) return;
    let živ = true;
    api.offers(item.id)
      .then((d) => živ && setData(d))
      .catch(() => živ && setErr(true));
    return () => { živ = false; };
  }, [vidljiv, data, item.id]);

  // najjeftinija ponuda po marki (da izlog ne prikazuje pet puta isti Dukat iz pet lanaca)
  const ponude = (() => {
    if (!data) return [];
    const po = new Map<string, OfferRow>();
    for (const o of data.offers) {
      const k = o.brand_slug ?? `~${o.product_name}`;
      const p = po.get(k);
      const cijena = (x: OfferRow) => x.unit_price ?? x.cost;
      if (!p || cijena(o) < cijena(p)) po.set(k, o);
    }
    return [...po.values()]
      .filter((o) => !(o.brand_slug && skipped.includes(o.brand_slug)))
      .sort((a, b) => (a.unit_price ?? a.cost) - (b.unit_price ?? b.cost))
      .slice(0, MAX);
  })();

  const scroll = (d: number) => red.current?.scrollBy({ left: d * 0.8 * (red.current?.clientWidth ?? 300), behavior: "smooth" });

  return (
    <section className="izlog" ref={box}>
      <header>
        <h5>
          <span aria-hidden>{catEmoji(item.category)}</span> {item.name}
          {locked.length > 0 && <span className="izlog-lock">🔒 {locked.length === 1 ? "marka zaključana" : `${locked.length} marke zaključane`}</span>}
          {skipped.length > 0 && (
            <button className="izlog-skip" onClick={() => skipped.forEach((s) => unskip(item.id, s))} title="Vrati skrivene marke">
              ⊘ {skipped.length} skriveno ↺
            </button>
          )}
          {inBasket && !locked.length && <span className="izlog-in">u košarici</span>}
        </h5>
        <div className="izlog-act">
          <button className="link" onClick={() => compare(item)}>⚖ sve ponude</button>
          <button className="arr" onClick={() => scroll(-1)} aria-label="Lijevo">‹</button>
          <button className="arr" onClick={() => scroll(1)} aria-label="Desno">›</button>
        </div>
      </header>

      <div className="izlog-red" ref={red}>
        {/* kosturi se crtaju i prije dohvata — da red zauzme visinu i lijeno učitavanje ne krene za sve odjednom */}
        {!data && !err && Array.from({ length: 5 }, (_, i) => <div key={i} className="pcard skel" />)}
        {err && <p className="izlog-err">Ne mogu dovući ponude. Provjeri vezu.</p>}
        {data && !ponude.length && <p className="izlog-err">Nijedan lanac trenutno ne nudi ovu namirnicu.</p>}
        {ponude.map((o, idx) => {
          const slug = o.brand_slug ?? "";
          const on = !!slug && locked.includes(slug);
          const ime = o.brand_name ?? o.brand ?? "bez marke";
          return (
            <article key={slug || o.product_name} className={"pcard" + (on ? " on" : "")}>
              <div className="pimg">
                {o.img
                  ? <img src={`/p/${o.img}`} alt={o.product_name} loading="lazy" width={200} height={200} />
                  : <span className="pimg-no" aria-hidden>{catEmoji(item.category)}</span>}
                {idx === 0 && <span className="pbadge">najjeftinije</span>}
                {o.brand_kind === "trgovacka" && <span className="pbadge priv">trgovačka marka</span>}
              </div>
              <div className="pbody">
                <b className="pbrand">{ime}</b>
                <span className="pname" title={o.product_name}>{o.product_name}</span>
                <span className="pmeta">
                  {o.chain_name ?? o.chain}
                  {o.size ? ` · ${sizeOf(o.size, item.unit)}` : ""}
                </span>
                <div className="pcijena">
                  <b>{eur(o.price)}</b>
                  {o.unit_price != null && <span>{eur(o.unit_price)}/{item.unit === "kom" ? "kom" : "kg·l"}</span>}
                </div>
                <div className="pact">
                  <button
                    className={"btn" + (on ? "" : " primary")}
                    onClick={() => (slug ? (on ? unlock(item.id, slug) : lock(item.id, slug, ime)) : lock(item.id, "", ime))}
                    disabled={!slug}
                    title={slug ? "" : "Marka nije prepoznata — ne mogu je zaključati"}
                  >
                    {on ? "✓ u košarici" : "+ u košaricu"}
                  </button>
                  <button
                    className="pno"
                    onClick={() => skip(item.id, slug, ime)}
                    disabled={!slug}
                    title="Ovo ne kupujem — skrij ovu marku iz izloga i izračuna"
                    aria-label="Ovo ne kupujem"
                  >
                    ⊘
                  </button>
                </div>
              </div>
            </article>
          );
        })}
      </div>
    </section>
  );
}
