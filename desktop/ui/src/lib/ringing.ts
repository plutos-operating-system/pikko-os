// What the card on the desktop and the lock screen share about things that ring.
import { useEffect, useState } from "preact/hooks";
import type { Call } from "../gen/Call";
import type { RingAnswer } from "../gen/RingAnswer";
import type { RingKind } from "../gen/RingKind";
import { call } from "./bridge";

/** A button counts this long after what rings came or changed, so a click meant for what was there
 * before doesn't stop an alarm. */
export const ARM_MS = 600;

/** The button beside Stop. */
export const LATER: Record<RingKind, { words: string; answer: RingAnswer }> = {
  alarm: { words: "Snooze 10 minutes", answer: "snooze" },
  timer: { words: "Add a minute", answer: "add_minute" },
};

/** For the buttons about `shown`, whatever string stands for it. `armed`: they count. `error`: the
 * words of an answer that didn't get through. Both begin anew when something else is shown. */
export function useAnswers(shown: string) {
  const [armedFor, setArmedFor] = useState<string | null>(null);
  const [failed, setFailed] = useState({ shown, words: "" });
  useEffect(() => {
    const t = window.setTimeout(() => setArmedFor(shown), ARM_MS);
    return () => window.clearTimeout(t);
  }, [shown]);
  const send = (c: Call) => {
    setFailed({ shown, words: "" });
    call(c).catch((e: unknown) => setFailed({ shown, words: e instanceof Error ? e.message : String(e) }));
  };
  return { armed: armedFor === shown, error: failed.shown === shown ? failed.words : "", send };
}
