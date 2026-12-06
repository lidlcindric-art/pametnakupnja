"use client";
import { useEffect, useMemo, useState } from "react";
import { fold, type Item } from "@/lib/api";
import type { Basket, Locks, Skips } from "@/app/page";
import Qty from "@/components/Qty";
import Izlog from "@/components/Izlog";
import { catEmoji } from "@/lib/ui";

const VIEW_KEY = "pk-view";

export default function Catalog({
  items, basket, add, setQty, compare, locks, lock, unlock, skips, skip, unskip,
}: {
  items: Item[]; basket: Basket; add: (id: number) => void; setQty: (id: number, q: number) => void;
  compare: (i: Item) => void;
  locks: Locks; lock: (id: number, slug: string, label: string) => void; unlock: (id: number, slug: string) => void;
  skips: Skips; skip: (id: number, slug: string, label: string) => void; unskip: (id: number, slug: string) => void;
}) {
  const [q, setQ] = useState("");
  const [cat, setCat] = useState<string>("");
  // "izlog" = vodoravni redovi stvarnih proizvoda sa slikama; "mreza" = brzo dodavanje namirnica
  const [view, setView] = useState<"izlog" | "mreza">("izlog");
  useEffect(() => {
    try { const v = localStorage.getItem(VIEW_KEY); if (v === "mreza" || v === "izlog") setView(v); } catch {}
  }, []);
  useEffect(() => { try { localStorage.setItem(VIEW_KEY, view); } catch {} }, [view]);
  const cats = useMemo(() => [...new Set(items.map((i) => i.category))], [items]);
  const shown = useMemo(() => {
    const f = fold(q.trim());
    return items.filter((i) => (!cat || i.category === cat) && (!f || fold(i.name).includes(f) || i.slug.includes(f)));
  }, [items, q, cat]);
  const grouped = useMemo(() => {
    const m = new Map<string, Item[]>();
    for (const i of shown) m.set(i.category, [...(m.get(i.category) ?? []), i]);
    return [...m.entries()];
  }, [shown]);

  return (
    <div>
      <div className="searchbar">
        <div className="search">
          <span aria-hidden>🔍</span>
          <input
            type="search" inputMode="search" enterKeyHint="search"
            placeholder="Traži namirnicu — mlijeko, brašno, piletina…"
            value={q} onChange={(e) => setQ(e.target.value)} aria-label="Traži namirnicu"
          />
          {q && <button className="x" onClick={() => setQ("")} aria-label="Obriši">✕</button>}
        </div>
        <div className="viewsw" role="tablist" aria-label="Prikaz">
          <button className={view === "izlog" ? "on" : ""} onClick={() => setView("izlog")} aria-pressed={view === "izlog"}>🖼 Izlog</button>
          <button className={view === "mreza" ? "on" : ""} onClick={() => setView("mreza")} aria-pressed={view === "mreza"}>☰ Popis</button>
        </div>
        <div className="scroller" role="tablist">
          <button className={"pill" + (!cat ? " on" : "")} onClick={() => setCat("")}>Sve</button>
          {cats.map((c) => (
            <button key={c} className={"pill" + (cat === c ? " on" : "")} onClick={() => setCat(cat === c ? "" : c)}>
              {catEmoji(c)} {c}
            </button>
          ))}
        </div>
      </div>

      {!items.length && (
        <div className="grid">{Array.from({ length: 12 }, (_, i) => <div key={i} className="item card skel" />)}</div>
      )}
      {view === "izlog" && grouped.map(([c, list]) => (
        <section key={c} className="group">
          <h4>{catEmoji(c)} {c} <span>{list.length}</span></h4>
          {list.map((i) => (
            <Izlog
              key={i.id} item={i} locked={locks[i.id] ?? []} lock={lock} unlock={unlock}
              skipped={skips[i.id] ?? []} skip={skip} unskip={unskip}
              inBasket={!!basket[i.id]} compare={compare}
            />
          ))}
        </section>
      ))}

      {view === "mreza" && grouped.map(([c, list]) => (
        <section key={c} className="group">
          <h4>{catEmoji(c)} {c} <span>{list.length}</span></h4>
          <div className="grid">
            {list.map((i) => {
              const n = basket[i.id];
              return (
                <div
                  key={i.id} className={"item card" + (n ? " in" : "")}
                  onClick={() => !n && add(i.id)} role="button" tabIndex={0}
                  onKeyDown={(e) => e.key === "Enter" && !n && add(i.id)}
                >
                  <span className="name">{i.name}</span>
                  <button
                    className="cmp-btn" title={`Usporedi marke — ${i.name}`} aria-label={`Usporedi marke za ${i.name}`}
                    onClick={(e) => { e.stopPropagation(); compare(i); }}
                  >⚖</button>
                  {n ? <Qty n={n} set={(x) => setQty(i.id, x)} /> : <span className="add" aria-label={"Dodaj " + i.name}>+</span>}
                </div>
              );
            })}
          </div>
        </section>
      ))}
      {items.length > 0 && !shown.length && (
        <div className="empty">
          <span>🤷</span>
          <p>Nema „{q}“ u katalogu. Pokušaj općenitiji naziv (npr. „sir“ umjesto marke).</p>
        </div>
      )}
    </div>
  );
}
