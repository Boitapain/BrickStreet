// The window: a light sidebar to switch screens, the work on the right.
// Navigation is a small piece of state: no router library needed yet.
import { useEffect, useState } from "react";
import { Brick } from "./Brick";
import { HealthScreen, NetworkScreen } from "./Health";
import { Backdrop } from "./Motion";
import { SearchScreen } from "./Search";
import { SetView } from "./SetView";

type Simple = "search" | "health" | "network";
type Screen = { name: Simple } | { name: "set"; setNum: string };

const NAV: { name: Simple; label: string }[] = [
  { name: "search", label: "Sets" },
  { name: "health", label: "Santé des données" },
  { name: "network", label: "Journal réseau" },
];

export default function App() {
  const [screen, setScreen] = useState<Screen>({ name: "search" });
  const current = screen.name === "set" ? "search" : screen.name;

  // A new screen starts at its top, not where the previous one was scrolled.
  useEffect(() => window.scrollTo(0, 0), [screen]);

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
        {screen.name === "search" && <SearchScreen onOpen={(setNum) => setScreen({ name: "set", setNum })} />}
        {screen.name === "set" && <SetView setNum={screen.setNum} onBack={() => setScreen({ name: "search" })} />}
        {screen.name === "health" && <HealthScreen />}
        {screen.name === "network" && <NetworkScreen />}
      </main>
    </div>
  );
}
