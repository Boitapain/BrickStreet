// The picture of a set. The app serves it from its disk cache, downloading
// it once the first time (see src-tauri/src/pictures.rs): the page never
// talks to an outside server itself.
import { convertFileSrc } from "@tauri-apps/api/core";
import { useState } from "react";
import { Brick, brickColor } from "./Brick";

type Status = "loading" | "shown" | "missing";

/** The set picture, with the colored brick while it loads or if there is none. */
export function SetPicture({ setNum, variant = "card" }: { setNum: string; variant?: "card" | "thumb" | "hero" }) {
  const [status, setStatus] = useState<Status>("loading");
  const brick = variant === "thumb" ? 26 : variant === "hero" ? 64 : 44;
  return (
    <span className={`picture ${variant} ${status}`} style={{ "--tint": brickColor(setNum) } as React.CSSProperties}>
      {status !== "shown" && <Brick color={brickColor(setNum)} size={brick} />}
      {status !== "missing" && (
        <img
          src={convertFileSrc(setNum, "setimg")}
          alt=""
          loading="lazy"
          decoding="async"
          onLoad={() => setStatus("shown")}
          onError={() => setStatus("missing")}
        />
      )}
    </span>
  );
}
