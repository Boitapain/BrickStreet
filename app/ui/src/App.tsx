// The window: a light sidebar to switch screens, the work on the right.
// Navigation is a small piece of state: no router library needed yet.
import { useEffect, useState } from "react";
import type { CatalogFilter } from "./api";
import { Brick } from "./Brick";
import { CatalogScreen } from "./Catalog";
import { HealthScreen, NetworkScreen } from "./Health";
import { Backdrop } from "./Motion";
import { SearchScreen } from "./Search";
import { SetView } from "./SetView";

type Simple = "search" | "catalog" | "health" | "network";
type Screen =
  | { name: Simple; filter?: CatalogFilter }
  | { name: "set"; setNum: string; from: Simple };

const NAV: { name: Simple; label: string }[] = [
  { name: "search", label: "Accueil" },
  { name: "catalog", label: "Catalogue" },
  { name: "health", label: "Santé des données" },
  { name: "network", label: "Journal réseau" },
];

export default function App() {
  const [screen, setScreen] = useState<Screen>({ name: "search" });
  const current = screen.name === "set" ? screen.from : screen.name;

  // A new screen starts at its top, not where the previous one was scrolled.
  useEffect(() => {
    window.scrollTo(0, 0);
  }, [screen]);

  return (
    <div className="app">
      <Backdrop />
      <aside className="sidebar">
        <div className="brand">
          <Brick color="#d01012" size={28} />
          BrickStreet
        </div>
        <nav className="nav" aria-label="Écrans">
          {NAV.map((item) => (
            <button
              key={item.name}
              aria-current={current === item.name ? "page" : undefined}
              onClick={() => setScreen({ name: item.name })}
            >
              {item.label}
            </button>
          ))}
        </nav>
        <p className="sidebar-foot">
          100 % local, aucune télémétrie. LEGO® est une marque du groupe LEGO, qui ne parraine ni n'approuve ce projet.
        </p>
      </aside>

      <main className="work">
        {screen.name === "search" && (
          <SearchScreen
            onOpen={(setNum) => setScreen({ name: "set", setNum, from: "search" })}
            onBrowse={(filter) => setScreen({ name: "catalog", filter })}
          />
        )}
        {screen.name === "catalog" && (
          <CatalogScreen
            // A new key remounts the screen when it is opened with another filter.
            key={JSON.stringify(screen.filter ?? {})}
            initial={screen.filter}
            onOpen={(setNum) => setScreen({ name: "set", setNum, from: "catalog" })}
          />
        )}
        {screen.name === "set" && (
          <SetView setNum={screen.setNum} onBack={() => setScreen({ name: screen.from })} />
        )}
        {screen.name === "health" && <HealthScreen />}
        {screen.name === "network" && <NetworkScreen />}
      </main>
    </div>
  );
}
