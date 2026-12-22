// Small motion helpers: the colored backdrop behind the glass, and numbers
// that count up when a screen opens. No animation library: a few lines of
// requestAnimationFrame are enough.
import { useEffect, useState } from "react";

/** The blurred blue, yellow and red blobs that the glass cards sit on. */
export function Backdrop() {
  return (
    <div className="backdrop" aria-hidden="true">
      <span className="b1" />
      <span className="b2" />
      <span className="b3" />
      <span className="b4" />
    </div>
  );
}

function prefersLessMotion(): boolean {
  return typeof window !== "undefined" && window.matchMedia?.("(prefers-reduced-motion: reduce)").matches === true;
}

/**
 * Returns a value that runs from 0 to `target` in `duration` ms, slowing at
 * the end. The final value is always exactly `target`, so what the user
 * reads once the motion stops is the real number.
 */
export function useCountUp(target: number, duration = 900): number {
  const [value, setValue] = useState(() => (prefersLessMotion() ? target : 0));

  useEffect(() => {
    if (prefersLessMotion()) {
      setValue(target);
      return;
    }
    let frame = 0;
    const start = performance.now();
    const tick = (now: number) => {
      const t = Math.min(1, (now - start) / duration);
      const eased = 1 - Math.pow(1 - t, 3); // ease-out cubic
      setValue(t < 1 ? target * eased : target);
      if (t < 1) frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frame);
  }, [target, duration]);

  return value;
}

/** A whole number that counts up, written the French way (28 953). */
export function CountUp({ value }: { value: number }) {
  const shown = useCountUp(value);
  return <>{Math.round(shown).toLocaleString("fr-FR")}</>;
}
