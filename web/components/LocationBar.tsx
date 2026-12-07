"use client";
import { useEffect, useRef, useState } from "react";
import { api, type NearStore, type Place } from "@/lib/api";
import { directionsUrl, type LocState } from "@/lib/location";

const RADII = [2, 5, 10, 20];

function statusText(L: LocState) {
  if (L.status === "ok" && L.src === "rucno") return `Mjesto: ${L.place}`;
  switch (L.status) {
    case "waiting": return "Tražim lokaciju…";
    case "denied": return "Pristup lokaciji je odbijen — dopusti ga u postavkama preglednika ili upiši mjesto.";
    case "error": return "GPS ne daje lokaciju — upiši mjesto ispod.";
    case "unsupported": return "Uređaj ne podržava lokaciju — upiši mjesto ispod.";
    default: return null;
  }
}

/** Ručni unos mjesta — radi uvijek, i bez GPS-a. */
function MjestoUnos({ L }: { L: LocState }) {
  const [q, setQ] = useState("");
  const [lista, setLista] = useState<Place[] | null>(null);
  const [trazi, setTrazi] = useState(false);
  useEffect(() => {
    const t = q.trim();
    if (t.length < 2) { setLista(null); return; }
    setTrazi(true);
    const id = setTimeout(() => {
      api.places(t).then((r) => setLista(r.places)).catch(() => setLista([])).finally(() => setTrazi(false));
    }, 250);
    return () => clearTimeout(id);
  }, [q]);

  return (
    <div className="mjesto">
      <input
        type="search" value={q} onChange={(e) => setQ(e.target.value)}
        placeholder="Upiši mjesto (npr. Rijeka)" aria-label="Mjesto"
        autoComplete="address-level2" enterKeyHint="search"
      />
      {trazi && <p className="muted small">Tražim…</p>}
      {lista?.length === 0 && q.trim().length > 1 && !trazi && (
        <p className="muted small">Nema mjesta s tim imenom među poslovnicama.</p>
      )}
      {!!lista?.length && (
        <ul className="mjesta">
          {lista.map((p) => (
            <li key={p.city}>
              <button onClick={() => { L.setPlace(p.lat, p.lon, p.city); setQ(""); setLista(null); }}>
                <span>{p.city}</span>
                <span className="km">{p.stores} {p.stores === 1 ? "poslovnica" : "poslovnica"}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

function Radii({ L }: { L: LocState }) {
  return (
    <div className="seg" role="radiogroup" aria-label="Radijus">
      {RADII.map((r) => (
        <button key={r} role="radio" aria-checked={L.radius === r} className={L.radius === r ? "on" : ""} onClick={() => L.setRadius(r)}>
          {r} km
        </button>
      ))}
    </div>
  );
}

/** Gumb u zaglavlju: uključi lokaciju / promijeni radijus. */
export function LocationPill({ L }: { L: LocState }) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const h = (e: MouseEvent) => { if (!ref.current?.contains(e.target as Node)) setOpen(false); };
    document.addEventListener("click", h);
    return () => document.removeEventListener("click", h);
  }, [open]);

  if (!L.enabled)
    return <button className="pillbtn" onClick={L.enable} title="Prikaži trgovine u blizini">📍 <span className="hide-xs">U blizini</span></button>;
  return (
    <div className="pop-wrap" ref={ref}>
      <button className={"pillbtn on" + (L.status !== "ok" ? " warn" : "")} onClick={() => setOpen(!open)} aria-expanded={open}>
        📍 {L.status === "ok" ? `${L.radius} km` : L.status === "waiting" ? "…" : "!"}
      </button>
      {open && (
        <div className="pop card">
          <b>Trgovine u krugu</b>
          {statusText(L) && <p className="muted small">{statusText(L)}</p>}
          <Radii L={L} />
          {(L.status === "denied" || L.status === "error" || L.status === "unsupported" || L.src === "rucno") && (
            <>
              <MjestoUnos L={L} />
              <button className="link" onClick={L.retry}>Pokušaj ponovno GPS-om</button>
            </>
          )}
          <button className="link danger" onClick={() => { L.disable(); setOpen(false); }}>Isključi lokaciju</button>
        </div>
      )}
    </div>
  );
}

/** Traka u košarici + popis poslovnica u krugu. */
export default function LocationBar({ L, names }: { L: LocState; names: Map<string, string> }) {
  const [stores, setStores] = useState<NearStore[] | null>(null);
  useEffect(() => {
    if (!L.loc) { setStores(null); return; }
    api.stores(L.loc.lat, L.loc.lon, L.radius).then((r) => setStores(r.stores)).catch(() => setStores(null));
  }, [L.loc, L.radius]);

  if (!L.enabled)
    return (
      <div className="loc card">
        <div className="loc-ic">📍</div>
        <div className="grow">
          <b>Samo trgovine u blizini</b>
          <p className="muted small">Usporedi lance koji imaju poslovnicu do 5 km od tebe. Ako GPS ne radi, mjesto možeš upisati.</p>
        </div>
        <button className="btn primary sm" onClick={L.enable}>Uključi</button>
      </div>
    );

  const byChain = new Map<string, NearStore[]>();
  for (const s of stores ?? []) byChain.set(s.chain, [...(byChain.get(s.chain) ?? []), s]);

  return (
    <div className="loc card col">
      <div className="loc-row">
        <div className="loc-ic on">📍</div>
        <div className="grow">
          <b>{L.status === "ok" ? "Trgovine u krugu" : statusText(L)}</b>
          {stores && <p className="muted small">{stores.length} poslovnica · {byChain.size} lanaca</p>}
        </div>
        <button className="link muted" onClick={L.disable} aria-label="Isključi lokaciju">✕</button>
      </div>
      {L.status === "ok" && <Radii L={L} />}
      {(L.status === "denied" || L.status === "error" || L.status === "unsupported") && (
        <>
          <MjestoUnos L={L} />
          <button className="link" onClick={L.retry}>Pokušaj ponovno GPS-om</button>
        </>
      )}
      {L.status === "ok" && L.src === "rucno" && (
        <button className="link muted small" onClick={L.retry}>Koristi GPS umjesto mjesta</button>
      )}
      {stores && stores.length > 0 && (
        <details className="near">
          <summary>Prikaži poslovnice</summary>
          <ul>
            {[...byChain.entries()].map(([chain, list]) => (
              <li key={chain}>
                <b>{names.get(chain) ?? chain}</b>
                {list.slice(0, 3).map((s) => (
                  <a key={s.store_id} href={directionsUrl(s.lat, s.lon)} target="_blank" rel="noreferrer">
                    <span>{s.address}, {s.city}</span>
                    <span className="km">{s.geo === "city" ? "~" : ""}{s.dist_km.toFixed(1)} km</span>
                  </a>
                ))}
                {list.length > 3 && <small className="muted">+ još {list.length - 3}</small>}
              </li>
            ))}
          </ul>
        </details>
      )}
    </div>
  );
}
